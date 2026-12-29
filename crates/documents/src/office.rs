//! Word, PowerPoint (đọc thẳng XML trong gói zip) và bảng tính.

use crate::{MAX_TEXT, Place, Section, bad};
use calamine::Reader as _;
use gfw_core::{Error, Result};
use quick_xml::events::Event;
use std::io::Read;
use std::path::Path;

type Zip = zip::ZipArchive<std::fs::File>;

fn open(path: &Path) -> Result<Zip> {
    zip::ZipArchive::new(std::fs::File::open(path)?).map_err(bad)
}

/// XML của Office lớn hơn chữ bên trong nhiều lần, nhưng vẫn phải có giới hạn.
fn entry(zip: &mut Zip, name: &str) -> Result<String> {
    let mut text = String::new();
    let limit = MAX_TEXT as u64 * 10;
    zip.by_name(name).map_err(bad)?.take(limit).read_to_string(&mut text).map_err(bad)?;
    if text.len() as u64 == limit { Err(Error::DocumentTooLarge) } else { Ok(text) }
}

/// Đi qua từng đoạn văn: `(kiểu đoạn, chữ)`. Ô trong một hàng của bảng cách nhau bằng " | ".
/// Tên thẻ của Word (`w:`) và PowerPoint (`a:`) giống nhau sau khi bỏ tiền tố.
fn paragraphs(xml: &str, mut on: impl FnMut(&str, &str)) -> Result<()> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let (mut text, mut style, mut in_text, mut cells) = (String::new(), String::new(), false, 0usize);
    loop {
        let event = reader.read_event().map_err(bad)?;
        match &event {
            Event::Start(e) | Event::Empty(e) => {
                let open = matches!(event, Event::Start(_));
                match e.local_name().as_ref() {
                    "t" => in_text = open,
                    "tab" => text.push('\t'),
                    "br" | "cr" => text.push('\n'),
                    "tr" if open => cells = 1,
                    "pStyle" => {
                        let mut all = e.attributes().flatten();
                        if let Some(v) = all.find(|a| a.key.local_name().as_ref() == "val") {
                            style = v.value.to_string();
                        }
                    }
                    _ => {}
                }
            }
            Event::Text(t) if in_text => text += t,
            Event::GeneralRef(r) if in_text => match r.resolve_char_ref().map_err(bad)? {
                Some(c) => text.push(c),
                None => text += quick_xml::escape::resolve_xml_entity(r).unwrap_or_default(),
            },
            Event::End(e) => match e.local_name().as_ref() {
                "t" => in_text = false,
                "p" if cells == 0 => {
                    on(&style, &text);
                    text.clear();
                    style.clear();
                }
                // Trong bảng, cả hàng là một dòng.
                "p" => text.push(' '),
                "tc" => text += "| ",
                "tr" => {
                    on("", text.trim_end_matches(['|', ' ']));
                    text.clear();
                    style.clear();
                    cells = 0;
                }
                _ => {}
            },
            Event::Eof => return Ok(()),
            _ => {}
        }
    }
}

pub fn docx(path: &Path) -> Result<Vec<Section>> {
    let xml = entry(&mut open(path)?, "word/document.xml")?;
    let mut out = vec![Section { place: Place::Heading(String::new()), text: String::new() }];
    paragraphs(&xml, |style, text| {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        // "Điều 1." viết thường vẫn là mốc trích dẫn tốt trong hợp đồng Việt Nam.
        let short = text.chars().count() <= 120;
        let article = text.strip_prefix("Điều ").is_some_and(|t| t.starts_with(|c: char| c.is_ascii_digit()));
        if short && (style.starts_with("Heading") || style == "Title" || article) {
            out.push(Section { place: Place::Heading(text.into()), text: String::new() });
        }
        if let Some(s) = out.last_mut() {
            s.text += text;
            s.text.push('\n');
        }
    })?;
    Ok(out)
}

pub fn pptx(path: &Path) -> Result<Vec<Section>> {
    let mut zip = open(path)?;
    let number = |n: &str| n.strip_prefix("ppt/slides/slide")?.strip_suffix(".xml")?.parse::<u32>().ok();
    let mut slides: Vec<(u32, String)> = zip
        .file_names()
        .filter_map(|n| {
            let n = n.ok()?;
            Some((number(&n)?, n.into_owned()))
        })
        .collect();
    slides.sort();
    slides
        .into_iter()
        .map(|(n, name)| {
            let mut text = String::new();
            paragraphs(&entry(&mut zip, &name)?, |_, t| {
                text += t;
                text.push('\n');
            })?;
            Ok(Section { place: Place::Slide(n), text })
        })
        .collect()
}

/// Mục nào cũng lặp lại hàng đầu của trang tính, để số nào cũng đi cùng tên cột.
pub fn sheets(path: &Path) -> Result<Vec<Section>> {
    let mut book = calamine::open_workbook_auto(path).map_err(bad)?;
    let mut out = vec![];
    for name in book.sheet_names() {
        let Ok(range) = book.worksheet_range(&name) else { continue };
        let first = range.start().map_or(1, |(row, _)| row + 1);
        let rows: Vec<(u32, String)> = range
            .rows()
            .zip(first..)
            .map(|(r, n)| (n, r.iter().map(ToString::to_string).collect::<Vec<_>>().join(" | ")))
            .filter(|(_, r)| r.chars().any(char::is_alphanumeric))
            .collect();
        let Some(((_, head), body)) = rows.split_first() else { continue };
        if body.is_empty() {
            out.push(Section { place: Place::Sheet(name, first), text: head.clone() });
            continue;
        }
        // Vừa một đoạn, để bước cắt sau không tách hàng khỏi tiêu đề.
        let room = crate::CHUNK.saturating_sub(head.chars().count() + 1);
        let mut left = 0;
        for (n, row) in body {
            let need = row.chars().count() + 1;
            if need > left {
                out.push(Section { place: Place::Sheet(name.clone(), *n), text: head.clone() });
                left = room;
            }
            left = left.saturating_sub(need);
            if let Some(s) = out.last_mut() {
                s.text.push('\n');
                s.text += row;
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn package(dir: &Path, name: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
        let path = dir.join(name);
        let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (n, text) in files {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(text.as_bytes()).unwrap();
        }
        z.finish().unwrap();
        path
    }

    #[test]
    fn word_headings_tables_and_entities() {
        let dir = tempfile::tempdir().unwrap();
        let xml = r#"<w:document xmlns:w="w"><w:body>
          <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Phạt vi phạm</w:t></w:r></w:p>
          <w:p><w:r><w:t>Tối đa </w:t></w:r><w:r><w:t>8% &amp; bồi thường</w:t></w:r></w:p>
          <w:p><w:r><w:t>Điều 5. Bảo hành</w:t></w:r></w:p>
          <w:tbl><w:tr><w:tc><w:p><w:r><w:t>Máy</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>24 tháng</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
        </w:body></w:document>"#;
        let s = crate::read(&package(dir.path(), "a.docx", &[("word/document.xml", xml)])).unwrap();
        assert_eq!(s[1].place, Place::Heading("Phạt vi phạm".into()));
        assert_eq!(s[1].text, "Phạt vi phạm\nTối đa 8% & bồi thường\n");
        assert_eq!(s[2].place, Place::Heading("Điều 5. Bảo hành".into()));
        assert!(s[2].text.contains("Máy | 24 tháng"), "{:?}", s[2].text);
    }

    #[test]
    fn slides_come_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let slide = |t: &str| format!(r#"<p:sld xmlns:a="a" xmlns:p="p"><a:p><a:r><a:t>{t}</a:t></a:r></a:p></p:sld>"#);
        let (a, b) = (slide("Doanh thu"), slide("Kế hoạch"));
        let files = [("ppt/slides/slide10.xml", b.as_str()), ("ppt/slides/slide2.xml", a.as_str())];
        let s = crate::read(&package(dir.path(), "a.pptx", &files)).unwrap();
        assert_eq!((&s[0].place, s[0].text.trim()), (&Place::Slide(2), "Doanh thu"));
        assert_eq!((&s[1].place, s[1].text.trim()), (&Place::Slide(10), "Kế hoạch"));
    }

    #[test]
    fn every_part_of_a_sheet_keeps_the_header() {
        let dir = tempfile::tempdir().unwrap();
        let cell = |t: &str| {
            format!(r#"<table:table-cell office:value-type="string"><text:p>{t}</text:p></table:table-cell>"#)
        };
        let row = |a: &str, b: &str| format!("<table:table-row>{}{}</table:table-row>", cell(a), cell(b));
        let rows: String =
            (0..80).map(|i| row(&format!("SP{i:03}"), &format!("{} đồng cho mỗi máy", 1000 + i))).collect();
        let xml = format!(
            r#"<office:document-content xmlns:office="o" xmlns:table="t" xmlns:text="x"><office:body><office:spreadsheet>
            <table:table table:name="Bảng giá">{}{rows}</table:table></office:spreadsheet></office:body></office:document-content>"#,
            row("Mã", "Đơn giá")
        );
        let mime = "application/vnd.oasis.opendocument.spreadsheet";
        let manifest = r#"<manifest:manifest xmlns:manifest="m"/>"#;
        let files = [("mimetype", mime), ("META-INF/manifest.xml", manifest), ("content.xml", xml.as_str())];
        let parts = crate::chunks(&crate::read(&package(dir.path(), "a.ods", &files)).unwrap());
        assert!(parts.len() > 2);
        assert!(parts.iter().all(|p| p.text.starts_with("Mã | Đơn giá\n")));
        let hit = parts.iter().find(|p| p.text.contains("SP077 | 1077")).unwrap();
        let Place::Sheet(name, from) = &hit.place else { panic!("{hit:?}") };
        assert!(name == "Bảng giá" && *from > 2 && *from <= 79, "dòng {from}");
    }

    #[test]
    fn broken_files_are_errors() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.pdf", "a.docx", "a.pptx", "a.xlsx", "a.xls", "a.ods"] {
            let p = dir.path().join(name);
            std::fs::write(&p, "không phải tài liệu").unwrap();
            assert!(crate::read(&p).is_err(), "{name}");
        }
    }
}
