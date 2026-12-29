//! File mẫu là hợp đồng bịa, in bằng macOS với phông nhúng một phần như bản xuất từ Word.

use gfw_documents::{Place, chunks, read};
use std::path::Path;

#[test]
fn vietnamese_pdf_keeps_marks_and_pages() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hop-dong-du-lieu-test.pdf");
    let parts = chunks(&read(&path).unwrap());
    let find = |text: &str| parts.iter().find(|c| c.text.contains(text)).map(|c| c.place.clone());
    assert_eq!(find("giao trước"), Some(Place::Page(1)));
    assert_eq!(find("Thời hạn bảo hành 24 tháng"), Some(Place::Page(2)));
    assert_eq!(find("tổng mức phạt không quá 8%"), Some(Place::Page(2)));
}
