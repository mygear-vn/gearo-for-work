//! Đọc chữ từ tài liệu văn phòng rồi cắt thành đoạn để tìm kiếm.
//! File tới từ bên ngoài nên hàm `read` chỉ được gọi trong tiến trình con có sandbox, xem `gfw_service::documents`.

pub mod compare;
mod office;
pub mod write;

use gfw_core::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Các đuôi file đọc được.
pub const EXTENSIONS: [&str; 9] = ["pdf", "docx", "xlsx", "xls", "ods", "pptx", "txt", "md", "csv"];
/// Ảnh chụp và bản quét. Chỉ macOS có bộ nhận dạng chữ, xem `gfw_service::scan`.
pub const IMAGES: [&str; 8] = ["png", "jpg", "jpeg", "heic", "heif", "tif", "tiff", "webp"];
/// Ghi âm và video cuộc họp. Chỉ macOS có bộ nhận dạng giọng nói.
pub const RECORDINGS: [&str; 11] = ["m4a", "mp3", "wav", "aac", "aif", "aiff", "caf", "flac", "mp4", "mov", "m4v"];
/// Video họp dài có thể tới vài GB; phần hình không được đọc.
pub const MAX_RECORDING: u64 = 8_000_000_000;
pub const MAX_FILE: u64 = 100_000_000;
/// Chữ lấy ra từ một file; quá mức này thường là file cố tình nén để làm treo máy.
pub const MAX_TEXT: usize = 20_000_000;

/// Chỗ của đoạn chữ trong file gốc, để người đọc mở ra đối chiếu.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    Page(u32),
    /// Trang được nhận dạng từ hình, nên chữ có thể sai.
    Scan(u32),
    /// Ảnh một trang.
    Image,
    Slide(u32),
    /// Tên trang tính và dòng đầu của đoạn.
    Sheet(String, u32),
    /// Tiêu đề gần nhất phía trên. Rỗng nếu chưa có tiêu đề nào.
    Heading(String),
    Line(u32),
    /// Giây bắt đầu của đoạn ghi âm.
    Time(u32),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Section {
    pub place: Place,
    pub text: String,
}

pub fn supported(path: &Path) -> bool {
    is_image(path) || is_recording(path) || extension(path).is_some_and(|e| EXTENSIONS.contains(&e.as_str()))
}

pub fn is_image(path: &Path) -> bool {
    cfg!(target_os = "macos") && extension(path).is_some_and(|e| IMAGES.contains(&e.as_str()))
}

pub fn is_recording(path: &Path) -> bool {
    cfg!(target_os = "macos") && extension(path).is_some_and(|e| RECORDINGS.contains(&e.as_str()))
}

pub fn is_pdf(path: &Path) -> bool {
    extension(path).as_deref() == Some("pdf")
}

/// Trang ít hơn mức này thường là bản quét chỉ có số trang hoặc dấu của máy quét ở lớp chữ.
const THIN: usize = 40;

/// Số trang PDF gần như không có lớp chữ.
pub fn thin_pages(sections: &[Section]) -> Vec<u32> {
    let thin = |s: &Section| match s.place {
        Place::Page(n) if letters(&s.text) < THIN => Some(n),
        _ => None,
    };
    sections.iter().filter_map(thin).collect()
}

/// Thay các trang ít chữ bằng chữ nhận dạng được, nếu nhận dạng ra nhiều hơn.
pub fn with_scans(mut sections: Vec<Section>, scans: Vec<(u32, String)>) -> Vec<Section> {
    for (page, text) in scans {
        let scan = Section { place: Place::Scan(page), text };
        match sections.iter_mut().find(|s| s.place == Place::Page(page)) {
            Some(s) if letters(&scan.text) > letters(&s.text) => *s = scan,
            Some(_) => {}
            None => sections.push(scan),
        }
    }
    sections
}

fn letters(text: &str) -> usize {
    text.chars().filter(|c| c.is_alphanumeric()).count()
}

fn extension(path: &Path) -> Option<String> {
    Some(path.extension()?.to_str()?.to_lowercase())
}

fn bad(e: impl std::fmt::Display) -> Error {
    Error::InvalidFile(e.to_string())
}

pub fn read(path: &Path) -> Result<Vec<Section>> {
    if std::fs::metadata(path)?.len() > MAX_FILE {
        return Err(Error::DocumentTooLarge);
    }
    let sections = match extension(path).as_deref() {
        Some("pdf") => pdf(path)?,
        Some("docx") => office::docx(path)?,
        Some("pptx") => office::pptx(path)?,
        Some("xlsx" | "xls" | "ods") => office::sheets(path)?,
        Some("md") => headings(&text_file(path)?),
        Some("txt" | "csv") => lines(&text_file(path)?),
        _ => return Err(Error::DocumentUnsupported),
    };
    let size: usize = sections.iter().map(|s| s.text.len()).sum();
    if size > MAX_TEXT {
        return Err(Error::DocumentTooLarge);
    }
    if sections.iter().all(|s| s.text.trim().is_empty()) {
        return Err(Error::DocumentHasNoText);
    }
    Ok(sections)
}

fn pdf(path: &Path) -> Result<Vec<Section>> {
    let pages = pdf_extract::extract_text_by_pages(path).map_err(bad)?;
    Ok(pages.into_iter().zip(1..).map(|(text, n)| Section { place: Place::Page(n), text }).collect())
}

/// UTF-8, hoặc UTF-16 có dấu nhận biết như file do Notepad và Excel lưu.
fn text_file(path: &Path) -> Result<String> {
    let raw = std::fs::read(path)?;
    let utf16 = |from: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = raw[2..].as_chunks::<2>().0.iter().map(|b| from(*b)).collect();
        String::from_utf16(&units).map_err(|_| Error::DocumentEncoding)
    };
    match raw.as_slice() {
        [0xFF, 0xFE, ..] => utf16(u16::from_le_bytes),
        [0xFE, 0xFF, ..] => utf16(u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8(rest.to_vec()).map_err(|_| Error::DocumentEncoding),
        _ => String::from_utf8(raw).map_err(|_| Error::DocumentEncoding),
    }
}

/// Mỗi 40 dòng một mục, để trích dẫn chỉ được gần đúng chỗ.
fn lines(text: &str) -> Vec<Section> {
    let all: Vec<&str> = text.lines().collect();
    let part = |(i, l): (usize, &[&str])| Section { place: Place::Line(i as u32 * 40 + 1), text: l.join("\n") };
    all.chunks(40).enumerate().map(part).collect()
}

fn headings(text: &str) -> Vec<Section> {
    let mut out = vec![Section { place: Place::Heading(String::new()), text: String::new() }];
    let mut code = false;
    for line in text.lines() {
        code ^= line.trim_start().starts_with("```");
        let title = line.trim_start_matches('#');
        if !code && title.len() < line.len() && title.starts_with(' ') {
            out.push(Section { place: Place::Heading(title.trim().into()), text: String::new() });
        }
        if let Some(s) = out.last_mut() {
            s.text += line;
            s.text.push('\n');
        }
    }
    out
}

/// Độ dài một đoạn, tính theo ký tự; khoảng 300 token tiếng Việt.
const CHUNK: usize = 900;
/// Phần lặp lại của đoạn trước, để câu nằm ở chỗ cắt không mất ngữ cảnh.
const OVERLAP: usize = 120;

/// Cắt ở ranh giới dòng hoặc câu. Không bao giờ gộp hai trang để trích dẫn luôn đúng trang.
pub fn chunks(sections: &[Section]) -> Vec<Section> {
    let mut out: Vec<Section> = vec![];
    for s in sections {
        let clean = tidy(&s.text);
        let mut rest = clean.as_str();
        while !rest.is_empty() {
            let end = cut(rest, CHUNK);
            let text = rest[..end].trim();
            if !text.is_empty() {
                out.push(Section { place: s.place.clone(), text: text.into() });
            }
            if end == rest.len() {
                break;
            }
            // Lùi lại một chút, tới đầu một từ.
            let back = rest[..end].char_indices().rev().nth(OVERLAP).map_or(0, |(i, _)| i);
            let next = rest[back..end].find(char::is_whitespace).map_or(end, |i| back + i);
            rest = rest[if next == 0 { end } else { next }..].trim_start();
        }
    }
    out
}

/// Ghép các đoạn liền nhau lại thành chữ ban đầu, bỏ phần lặp mà `chunks` đã thêm.
pub fn join<'a>(parts: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    let mut out = String::new();
    let mut before = "";
    for (place, text) in parts {
        let same = !out.is_empty() && before == place;
        let mut ends = text.char_indices().map(|(i, c)| i + c.len_utf8()).take(OVERLAP + 1).collect::<Vec<_>>();
        ends.reverse();
        let repeated = ends.into_iter().find(|n| same && out.ends_with(&text[..*n])).unwrap_or(0);
        if repeated == 0 && !out.is_empty() {
            out.push('\n');
        }
        out += &text[repeated..];
        before = place;
    }
    out
}

/// Vị trí cắt, tính theo byte, không vượt quá `max` ký tự.
fn cut(s: &str, max: usize) -> usize {
    let Some((limit, _)) = s.char_indices().nth(max) else { return s.len() };
    let window = &s[..limit];
    let half = limit / 2;
    let after = |i: usize, len: usize| (i + len > half).then_some(i + len);
    window
        .rfind('\n')
        .and_then(|i| after(i, 1))
        .or_else(|| window.rfind(". ").and_then(|i| after(i, 2)))
        .or_else(|| window.rfind(' ').and_then(|i| after(i, 1)))
        .unwrap_or(limit)
}

/// Bỏ khoảng trắng thừa trong dòng và dòng trống liên tiếp.
fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if !words.is_empty() {
            out += &words.join(" ");
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_are_bounded_overlap_and_lose_nothing() {
        let text: String = (0..900).map(|i| format!("từ{i}{}", if i % 13 == 0 { ". " } else { " " })).collect();
        let pages = [
            Section { place: Place::Page(1), text: text.clone() },
            Section { place: Place::Page(2), text: "Trang hai ngắn.".into() },
        ];
        let c = chunks(&pages);
        assert!(c.len() > 5);
        assert!(c.iter().all(|c| c.text.chars().count() <= CHUNK));
        let all: String = c.iter().map(|c| format!("{} ", c.text)).collect();
        for i in 0..900 {
            assert!(all.contains(&format!("từ{i}")), "mất từ{i}");
        }
        assert_eq!(c.last().unwrap(), &pages[1], "không gộp hai trang");
        let whole = join(c.iter().map(|c| (if c.place == Place::Page(1) { "1" } else { "2" }, c.text.as_str())));
        let words = |t: &str| t.split_whitespace().map(String::from).collect::<Vec<_>>();
        assert_eq!(words(&whole), words(&format!("{text} Trang hai ngắn.")), "ghép lại phải đủ và không lặp");
        // Chữ dài không có khoảng trắng vẫn phải dừng.
        assert!(chunks(&[Section { place: Place::Line(1), text: "ữ".repeat(5000) }]).len() >= 5);
    }

    #[test]
    fn text_encodings() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.txt");
        let units: Vec<u8> = "Đơn giá".encode_utf16().flat_map(u16::to_le_bytes).collect();
        std::fs::write(&p, [&[0xFF, 0xFE], units.as_slice()].concat()).unwrap();
        assert_eq!(read(&p).unwrap()[0].text, "Đơn giá");
        std::fs::write(&p, [0x80, 0x81, 0x41]).unwrap();
        assert!(matches!(read(&p), Err(Error::DocumentEncoding)));
        std::fs::write(&p, " \n ").unwrap();
        assert!(matches!(read(&p), Err(Error::DocumentHasNoText)));
        assert!(read(&dir.path().join("a.exe")).is_err());
    }

    #[test]
    fn scans_replace_only_pages_without_text() {
        let page = |n, t: &str| Section { place: Place::Page(n), text: t.into() };
        let long = "Trang này có lớp chữ thật, dài hơn mức tối thiểu để không cần nhận dạng.";
        let pages = vec![page(1, long), page(2, "Trang 2"), page(3, "Hết tài liệu.")];
        assert_eq!(thin_pages(&pages), [2, 3]);
        let out = with_scans(pages, vec![(2, "Điều 4. Bảo hành 36 tháng.".into()), (3, "Hết".into())]);
        assert_eq!(out[1], Section { place: Place::Scan(2), text: "Điều 4. Bảo hành 36 tháng.".into() });
        assert_eq!(out[2].place, Place::Page(3), "lớp chữ có sẵn tốt hơn thì giữ");
        assert_eq!(with_scans(vec![], vec![(1, "a".into())])[0].place, Place::Scan(1));
    }

    #[test]
    fn markdown_headings_become_places() {
        let s = headings("mở đầu\n# Điều 1\nnội dung\n```\n# không phải tiêu đề\n```\n");
        assert_eq!(s.len(), 2);
        assert_eq!(s[1].place, Place::Heading("Điều 1".into()));
    }
}
