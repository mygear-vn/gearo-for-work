//! Tạo file Word và Excel từ Markdown do model viết. Chỉ dùng phần OOXML mà Word, Excel, Pages và LibreOffice đều đọc.

use gfw_core::{Error, Result};
use std::fmt::Write as _;
use std::io::{Cursor, Write as _};
use zip::write::SimpleFileOptions;

const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const S: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

fn pack(files: &[(&str, String)]) -> Result<Vec<u8>> {
    let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
    for (name, text) in files {
        zip.start_file(*name, SimpleFileOptions::default()).map_err(super::bad)?;
        zip.write_all(text.as_bytes())?;
    }
    Ok(zip.finish().map_err(super::bad)?.into_inner())
}

/// Bỏ ký tự điều khiển, vì XML 1.0 không cho phép và Word sẽ báo file hỏng.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\t' => out.push(c),
            '\u{FFFE}' | '\u{FFFF}' => {}
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Các ô của một dòng bảng Markdown. `None` nếu không phải dòng bảng.
fn cells(line: &str) -> Option<Vec<String>> {
    let inner = line.trim().strip_prefix('|')?;
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    let hidden = inner.replace("\\|", "\u{1}");
    Some(hidden.split('|').map(|c| c.trim().replace('\u{1}', "|")).collect())
}

fn is_ruler(row: &[String]) -> bool {
    row.iter().all(|c| c.contains('-') && c.chars().all(|c| matches!(c, '-' | ':' | ' ')))
}

/// Chữ có **đậm**, *nghiêng* và `mã`. Dấu không có cặp thì giữ nguyên.
fn runs(text: &str, bold: bool) -> String {
    let mut out = String::new();
    let mut push = |t: &str, b: bool, i: bool| {
        for (n, part) in t.split("<br>").enumerate() {
            let style = [if b { "<w:b/>" } else { "" }, if i { "<w:i/>" } else { "" }].concat();
            let br = if n > 0 { "<w:br/>" } else { "" };
            let _ =
                write!(out, r#"<w:r><w:rPr>{style}</w:rPr>{br}<w:t xml:space="preserve">{}</w:t></w:r>"#, escape(part));
        }
    };
    let (mut rest, mut plain) = (text, String::new());
    while let Some(c) = rest.chars().next() {
        let mark = ["**", "*", "`"].into_iter().find(|m| rest.starts_with(m));
        let closed = mark.and_then(|m| {
            let body = &rest[m.len()..];
            let end = body.find(m).filter(|e| *e > 0)?;
            let inner = &body[..end];
            // "2 * 3 * 4" là phép nhân, không phải chữ nghiêng.
            (!inner.starts_with(' ') && !inner.ends_with(' ')).then_some((m, inner, &body[end + m.len()..]))
        });
        if let Some((m, inner, after)) = closed {
            if !plain.is_empty() {
                push(&std::mem::take(&mut plain), bold, false);
            }
            push(inner, bold || m == "**", m == "*");
            rest = after;
        } else {
            plain.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    if !plain.is_empty() {
        push(&plain, bold, false);
    }
    out
}

fn paragraph(style: &str, text: &str) -> String {
    format!(r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr>{}</w:p>"#, runs(text, false))
}

fn table(rows: &[Vec<String>]) -> String {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
    // Khổ A4 trừ lề hai bên, tính theo 1/20 point.
    let width = 9070 / columns;
    let mut out = String::from(r#"<w:tbl><w:tblPr><w:tblStyle w:val="TableGrid"/><w:tblW w:w="9070" w:type="dxa"/>"#);
    out += "<w:tblBorders>";
    for side in ["top", "left", "bottom", "right", "insideH", "insideV"] {
        let _ = write!(out, r#"<w:{side} w:val="single" w:sz="4" w:space="0" w:color="999999"/>"#);
    }
    out += "</w:tblBorders></w:tblPr><w:tblGrid>";
    out += &format!(r#"<w:gridCol w:w="{width}"/>"#).repeat(columns);
    out += "</w:tblGrid>";
    for (n, row) in rows.iter().enumerate() {
        out += if n == 0 { "<w:tr><w:trPr><w:tblHeader/></w:trPr>" } else { "<w:tr>" };
        for c in 0..columns {
            let text = row.get(c).map_or("", String::as_str);
            let _ = write!(
                out,
                r#"<w:tc><w:tcPr><w:tcW w:w="{width}" w:type="dxa"/></w:tcPr><w:p>{}</w:p></w:tc>"#,
                runs(text, n == 0)
            );
        }
        out += "</w:tr>";
    }
    // Word cần một đoạn sau bảng, nếu không hai bảng liền nhau dính làm một.
    out + "</w:tbl><w:p/>"
}

/// Văn bản Word từ Markdown: tiêu đề, đoạn, danh sách, bảng, chữ đậm và nghiêng.
pub fn docx(markdown: &str) -> Result<Vec<u8>> {
    let mut body = String::new();
    let mut lines = markdown.lines().peekable();
    let mut code = false;
    while let Some(line) = lines.next() {
        let text = line.trim();
        if text.starts_with("```") {
            code = !code;
            continue;
        }
        if code {
            body += &format!(r#"<w:p><w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#, escape(line));
            continue;
        }
        if text.is_empty() || (text.len() >= 3 && text.chars().all(|c| c == '-' || c == '*' || c == '_')) {
            continue;
        }
        if let Some(first) = cells(text) {
            let mut rows = vec![first];
            while let Some(row) = lines.peek().and_then(|l| cells(l)) {
                rows.push(row);
                lines.next();
            }
            rows.retain(|r| !is_ruler(r));
            if !rows.is_empty() {
                body += &table(&rows);
            }
            continue;
        }
        let level = text.bytes().take_while(|b| *b == b'#').count();
        if (1..=6).contains(&level) && text[level..].starts_with(' ') {
            body += &paragraph(&format!("Heading{}", level.min(3)), text[level..].trim());
            continue;
        }
        let deep = line.len() - line.trim_start().len() >= 2;
        if let Some(item) = ["- ", "* ", "+ "].iter().find_map(|m| text.strip_prefix(m)) {
            body += &paragraph(if deep { "ListBullet2" } else { "ListBullet" }, &format!("•\t{item}"));
            continue;
        }
        let digits = text.bytes().take_while(u8::is_ascii_digit).count();
        // Số giữ nguyên như model viết, để "Điều 3" và mục 3 không bị Word đánh lại.
        if (1..=3).contains(&digits) && [". ", ") "].iter().any(|m| text[digits..].starts_with(m)) {
            let (number, item) = (&text[..=digits], text[digits + 1..].trim());
            body += &paragraph(if deep { "ListBullet2" } else { "ListBullet" }, &format!("{number}\t{item}"));
            continue;
        }
        body += &paragraph("Normal", text.strip_prefix("> ").unwrap_or(text));
    }
    if body.is_empty() {
        return Err(Error::DocumentHasNoText);
    }
    let style = |id: &str, name: &str, ppr: &str, rpr: &str| {
        let default = if id == "Normal" { r#" w:default="1""# } else { "" };
        format!(
            r#"<w:style w:type="paragraph"{default} w:styleId="{id}"><w:name w:val="{name}"/><w:qFormat/><w:pPr>{ppr}</w:pPr><w:rPr>{rpr}</w:rPr></w:style>"#
        )
    };
    let heading = |n: u32, size: u32| {
        let ppr = format!(r#"<w:keepNext/><w:spacing w:before="240" w:after="80"/><w:outlineLvl w:val="{}"/>"#, n - 1);
        style(&format!("Heading{n}"), &format!("heading {n}"), &ppr, &format!(r#"<w:b/><w:sz w:val="{size}"/>"#))
    };
    let list = |id: &str, name: &str, left: u32| {
        let ppr = format!(
            r#"<w:tabs><w:tab w:val="left" w:pos="{left}"/></w:tabs><w:spacing w:after="60"/><w:ind w:left="{left}" w:hanging="360"/>"#
        );
        style(id, name, &ppr, "")
    };
    let styles = [
        style("Normal", "Normal", r#"<w:spacing w:after="120" w:line="276" w:lineRule="auto"/>"#, ""),
        heading(1, 32),
        heading(2, 28),
        heading(3, 26),
        list("ListBullet", "List Bullet", 360),
        list("ListBullet2", "List Bullet 2", 720),
        r#"<w:style w:type="table" w:styleId="TableGrid"><w:name w:val="Table Grid"/></w:style>"#.into(),
    ]
    .concat();
    // Times New Roman 13, khổ A4, lề trái 3 cm: gần với thể thức văn bản hành chính.
    let fonts = r#"<w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman" w:cs="Times New Roman" w:eastAsia="Times New Roman"/>"#;
    let page = r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1701" w:header="709" w:footer="709" w:gutter="0"/></w:sectPr>"#;
    pack(&[
        (
            "[Content_Types].xml",
            types("word/document.xml", "wordprocessingml.document", "word/styles.xml", "wordprocessingml.styles", ""),
        ),
        ("_rels/.rels", root("word/document.xml")),
        (
            "word/_rels/document.xml.rels",
            format!(
                r#"{HEAD}<Relationships xmlns="{RELS}"><Relationship Id="rId1" Type="{OFFICE}/styles" Target="styles.xml"/></Relationships>"#
            ),
        ),
        (
            "word/styles.xml",
            format!(
                r#"{HEAD}<w:styles xmlns:w="{W}"><w:docDefaults><w:rPrDefault><w:rPr>{fonts}<w:sz w:val="26"/><w:lang w:val="vi-VN"/></w:rPr></w:rPrDefault></w:docDefaults>{styles}</w:styles>"#
            ),
        ),
        ("word/document.xml", format!(r#"{HEAD}<w:document xmlns:w="{W}"><w:body>{body}{page}</w:body></w:document>"#)),
    ])
}

fn types(main: &str, main_type: &str, styles: &str, styles_type: &str, more: &str) -> String {
    let base = "application/vnd.openxmlformats-officedocument";
    format!(
        r#"{HEAD}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/{main}" ContentType="{base}.{main_type}.main+xml"/><Override PartName="/{styles}" ContentType="{base}.{styles_type}+xml"/>{more}</Types>"#
    )
}

fn root(main: &str) -> String {
    format!(
        r#"{HEAD}<Relationships xmlns="{RELS}"><Relationship Id="rId1" Type="{OFFICE}/officeDocument" Target="{main}"/></Relationships>"#
    )
}

/// Dòng CSV, có hiểu dấu nháy kép.
fn csv(line: &str, separator: char) -> Vec<String> {
    let (mut out, mut cell, mut quoted) = (vec![], String::new(), false);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' if quoted || cell.trim().is_empty() => quoted = !quoted,
            c if c == separator && !quoted => out.push(std::mem::take(&mut cell).trim().to_string()),
            c => cell.push(c),
        }
    }
    out.push(cell.trim().to_string());
    out
}

/// Bảng trong chữ model viết: ưu tiên bảng Markdown, không có thì đọc như CSV.
pub fn rows(text: &str) -> Vec<Vec<String>> {
    let table: Vec<_> = text.lines().filter_map(cells).filter(|r| !is_ruler(r)).collect();
    if !table.is_empty() {
        return table;
    }
    let lines: Vec<_> = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("```")).collect();
    let first = lines.first().copied().unwrap_or_default();
    let separator = [';', '\t'].into_iter().find(|s| first.contains(*s)).unwrap_or(',');
    lines.into_iter().map(|l| csv(l, separator)).collect()
}

/// Từng bảng Markdown trong chữ, gồm cả dòng tên cột.
pub fn tables(text: &str) -> Vec<Vec<Vec<String>>> {
    let (mut out, mut open) = (vec![], false);
    for line in text.lines() {
        let row = cells(line);
        if let Some(row) = &row
            && !is_ruler(row)
        {
            if !open {
                out.push(vec![]);
            }
            if let Some(t) = out.last_mut() {
                t.push(row.clone());
            }
        }
        open = row.is_some();
    }
    out
}

/// Chỉ nhận số viết liền. Mã "0001234", số điện thoại và "60.000.000" giữ nguyên là chữ để không bị hiểu sai.
fn number(cell: &str) -> Option<f64> {
    let digits = cell.strip_prefix('-').unwrap_or(cell);
    let whole = digits.split('.').next().unwrap_or_default();
    let plain = !whole.is_empty() && digits.bytes().all(|b| b.is_ascii_digit() || b == b'.') && digits.len() <= 15;
    // Ba chữ số sau dấu chấm có thể là hàng nghìn kiểu Việt Nam.
    let thousands = digits.split_once('.').is_some_and(|(_, d)| d.len() == 3 || d.is_empty() || d.contains('.'));
    if !plain || thousands || (whole.len() > 1 && whole.starts_with('0')) {
        return None;
    }
    cell.parse().ok()
}

fn column(mut n: usize) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, char::from(b'A' + (n % 26) as u8));
        if n < 26 {
            return out;
        }
        n = n / 26 - 1;
    }
}

/// Bảng tính một trang. Dòng đầu là tên cột. Không ghi công thức nào: chữ bắt đầu bằng "=" vẫn chỉ là chữ.
pub fn xlsx(text: &str) -> Result<Vec<u8>> {
    sheet(&rows(text))
}

pub fn sheet(rows: &[Vec<String>]) -> Result<Vec<u8>> {
    let columns = rows.iter().map(Vec::len).max().unwrap_or_default();
    if columns == 0 {
        return Err(Error::DocumentHasNoText);
    }
    let mut widths = String::new();
    for c in 0..columns {
        let longest = rows.iter().filter_map(|r| r.get(c)).map(|t| t.chars().count()).max().unwrap_or(0);
        let _ = write!(
            widths,
            r#"<col min="{0}" max="{0}" width="{1}" customWidth="1"/>"#,
            c + 1,
            longest.clamp(8, 60) + 2
        );
    }
    let mut data = String::new();
    for (r, row) in rows.iter().enumerate() {
        let _ = write!(data, r#"<row r="{}">"#, r + 1);
        for (c, cell) in row.iter().enumerate() {
            let at = format!("{}{}", column(c), r + 1);
            let cell = cell.replace("**", "").replace("<br>", " ");
            let _ = match number(&cell).filter(|_| r > 0) {
                Some(n) => write!(data, r#"<c r="{at}" s="{}"><v>{n}</v></c>"#, if n.fract() == 0.0 { 2 } else { 0 }),
                None => write!(
                    data,
                    r#"<c r="{at}" t="inlineStr" s="{}"><is><t xml:space="preserve">{}</t></is></c>"#,
                    u8::from(r == 0),
                    escape(&cell)
                ),
            };
        }
        data += "</row>";
    }
    let sheet_type = r#"<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#;
    let styles = r#"<fonts count="2"><font><sz val="11"/><name val="Arial"/></font><font><b/><sz val="11"/><name val="Arial"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="3"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/><xf numFmtId="1" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/></cellXfs>"#;
    let frozen = r#"<sheetViews><sheetView workbookViewId="0"><pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews>"#;
    pack(&[
        (
            "[Content_Types].xml",
            types("xl/workbook.xml", "spreadsheetml.sheet", "xl/styles.xml", "spreadsheetml.styles", sheet_type),
        ),
        ("_rels/.rels", root("xl/workbook.xml")),
        (
            "xl/workbook.xml",
            format!(
                r#"{HEAD}<workbook xmlns="{S}" xmlns:r="{OFFICE}"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            format!(
                r#"{HEAD}<Relationships xmlns="{RELS}"><Relationship Id="rId1" Type="{OFFICE}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="{OFFICE}/styles" Target="styles.xml"/></Relationships>"#
            ),
        ),
        ("xl/styles.xml", format!(r#"{HEAD}<styleSheet xmlns="{S}">{styles}</styleSheet>"#)),
        (
            "xl/worksheets/sheet1.xml",
            format!(
                r#"{HEAD}<worksheet xmlns="{S}">{frozen}<cols>{widths}</cols><sheetData>{data}</sheetData></worksheet>"#
            ),
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_back(name: &str, bytes: &[u8]) -> String {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        crate::read(&path).unwrap().into_iter().map(|s| s.text).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn word_files_keep_the_text_and_drop_the_marks() {
        let md = "# Tờ trình\n\nKính gửi **Ban Giám đốc** & <phòng> 2 * 3 * 4\u{8}\n\n- Mục *một*\n1. Bước đầu\n\n| Việc | Hạn |\n|---|:-:|\n| Báo giá | 20/04 |\n";
        let text = read_back("a.docx", &docx(md).unwrap());
        for want in ["Tờ trình", "Kính gửi Ban Giám đốc & <phòng> 2 * 3 * 4", "Mục một", "Bước đầu", "Báo giá", "20/04"]
        {
            assert!(text.contains(want), "thiếu {want}: {text}");
        }
        assert!(!text.contains("**") && !text.contains("---") && !text.contains('#'));
        assert!(docx(" \n").is_err());
    }

    #[test]
    fn sheets_accept_markdown_and_csv_without_changing_codes() {
        for table in [
            "Bảng:\n\n| Số hóa đơn | Tiền |\n|---|---|\n| 0001234 | 60000000 |\n| =1+1 | 1.234.567 |",
            "Số hóa đơn,Tiền\n0001234,60000000\n=1+1,\"1.234.567\"",
        ] {
            let text = read_back("a.xlsx", &xlsx(table).unwrap());
            for want in ["Số hóa đơn", "0001234", "60000000", "=1+1", "1.234.567"] {
                assert!(text.contains(want), "thiếu {want}: {text}");
            }
        }
        assert_eq!(["12", "-3.5", "0", "0.25"].map(number), [Some(12.0), Some(-3.5), Some(0.0), Some(0.25)]);
        assert_eq!(["012", "1.234", "1.2.3", "5%", "", "-", "."].map(number), [None; 7]);
        assert_eq!([0, 25, 26, 701, 702].map(column), ["A", "Z", "AA", "ZZ", "AAA"]);
    }
}
