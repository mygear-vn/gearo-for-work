//! Tìm đoạn tài liệu theo từ, chạy ngay trong SQLite nên không cần model nào.
//!
//! Tiếng Việt viết rời từng tiếng nên mỗi tiếng là một từ khóa, và cặp tiếng liền nhau ("hợp đồng")
//! được tìm thêm dưới dạng cụm để đoạn có đúng từ ghép xếp trên đoạn chỉ có từng tiếng lẻ.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Từ quá phổ biến, giữ lại chỉ làm nhiễu thứ hạng.
const STOP: &str = " là và của có cho các những một được với trong khi này đó thì mà ở từ đến về theo như \
    bao nhiêu gì nào ai đâu sao thế không hãy tôi bạn mình ra vào lại đã đang sẽ bị do nếu hay hoặc cũng rất \
    the a an of to in on and or is are was for with what which who how when where does do ";
const MAX_TERMS: usize = 32;

/// Dạng thống nhất: PDF trên macOS thường tách dấu khỏi chữ cái.
pub fn normal(text: &str) -> String {
    text.nfc().collect::<String>().to_lowercase()
}

/// Bỏ dấu, để "hop dong" tìm được "hợp đồng".
pub fn plain(text: &str) -> String {
    let base = text.nfd().filter(|c| !is_combining_mark(*c)).collect::<String>().to_lowercase();
    base.replace('đ', "d")
}

/// Câu tìm cho FTS5: `(cột, biểu thức)`. `None` nếu câu hỏi không có từ nào đáng tìm.
pub(crate) fn query(question: &str) -> Option<(&'static str, String)> {
    let text = normal(question);
    let accented = plain(&text) != text;
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let useful = |w: &&&str| !STOP.contains(&format!(" {w} "));
    let mut terms: Vec<String> = vec![];
    let mut add = |t: String| {
        if terms.len() < MAX_TERMS && !terms.contains(&t) {
            terms.push(t);
        }
    };
    for pair in words.windows(2).filter(|p| p.iter().all(|w| useful(&w))) {
        add(format!("\"{} {}\"", pair[0], pair[1]));
    }
    // Từ chỉ gồm chữ và số nên không thoát ra khỏi dấu ngoặc kép được.
    words.iter().filter(useful).for_each(|w| add(format!("\"{w}\"")));
    (!terms.is_empty()).then(|| (if accented { "body" } else { "plain" }, terms.join(" OR ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vietnamese_queries() {
        assert_eq!(plain("Điều khoản Hợp Đồng"), "dieu khoan hop dong");
        assert_eq!(normal("Hợp"), normal("Ho\u{31b}\u{323}p"));
        let (column, q) = query("Hợp đồng này phạt bao nhiêu?").unwrap();
        assert_eq!((column, q.as_str()), ("body", r#""hợp đồng" OR "hợp" OR "đồng" OR "phạt""#));
        assert_eq!(query("hop dong").unwrap().0, "plain");
        assert!(query("là gì?").is_none());
        // Cú pháp của FTS5 trong câu hỏi chỉ còn là chữ.
        let (_, q) = query(r#"x" OR body:* NEAR("#).unwrap();
        assert_eq!(q, r#""body near" OR "x" OR "body" OR "near""#);
    }
}
