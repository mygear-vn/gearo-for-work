//! So hai văn bản theo từng câu, không dùng model: chỗ nào khác là khác thật.

use similar::{Algorithm, ChangeTag, DiffOp, TextDiff, capture_diff_slices};

/// Một mẩu chữ và nó có bị đổi không.
pub type Piece = (String, bool);

#[derive(Clone, Debug, PartialEq)]
pub enum Difference {
    /// Chỉ có ở bản cũ.
    Removed(String),
    /// Chỉ có ở bản mới.
    Added(String),
    Changed {
        old: Vec<Piece>,
        new: Vec<Piece>,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Comparison {
    pub differences: Vec<Difference>,
    /// Số câu giống nhau.
    pub same: usize,
}

/// Hai câu giống nhau từ mức này trở lên thì coi là một câu đã sửa.
const ALIKE: f32 = 0.5;

/// Tách câu. PDF xuống dòng giữa câu, nên dòng tiếp theo bắt đầu bằng chữ thường được nối lại.
fn sentences(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = vec![];
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let goes_on = line.chars().next().is_some_and(char::is_lowercase);
        match lines.last_mut() {
            Some(last) if goes_on && !last.ends_with(['.', ':', ';', '!', '?']) => {
                last.push(' ');
                last.push_str(line);
            }
            _ => lines.push(line.into()),
        }
    }
    let mut out = vec![];
    for line in lines {
        let mut start = 0;
        for (i, _) in line.match_indices(['.', ';', '!', '?']) {
            let (before, after) = (&line[start..i], &line[i + 1..]);
            // "1. Phạm vi" và "TP. Hồ Chí Minh" không phải là hết câu.
            let word = before.split_whitespace().last().unwrap_or_default();
            let short = word.chars().count() <= 3;
            if after.starts_with(' ') && !short && after.trim_start().chars().next().is_some_and(char::is_uppercase) {
                out.push(line[start..=i].trim().to_string());
                start = i + 1;
            }
        }
        out.push(line[start..].trim().to_string());
    }
    out.retain(|s| !s.is_empty());
    out
}

fn pieces(old: &str, new: &str) -> (Vec<Piece>, Vec<Piece>, f32) {
    let diff = TextDiff::from_words(old, new);
    let (mut a, mut b): (Vec<Piece>, Vec<Piece>) = (vec![], vec![]);
    let mut push = |to_new: bool, text: &str, changed: bool| {
        let side = if to_new { &mut b } else { &mut a };
        match side.last_mut() {
            Some((t, c)) if *c == changed => t.push_str(text),
            _ => side.push((text.into(), changed)),
        }
    };
    for c in diff.iter_all_changes() {
        match c.tag() {
            ChangeTag::Equal => {
                push(false, c.value(), false);
                push(true, c.value(), false);
            }
            ChangeTag::Delete => push(false, c.value(), true),
            ChangeTag::Insert => push(true, c.value(), true),
        }
    }
    let ratio = diff.ratio();
    (a, b, ratio)
}

/// Ghép câu bị bỏ với câu thêm vào gần giống nó nhất, giữ đúng thứ tự.
fn replaced(old: &[String], new: &[String], out: &mut Vec<Difference>) {
    let mut from = 0;
    for o in old {
        let close = new[from..].iter().take(12).map(|n| pieces(o, n)).enumerate();
        let best = close.filter(|(_, p)| p.2 >= ALIKE).max_by(|a, b| a.1.2.total_cmp(&b.1.2));
        if let Some((skip, (a, b, _))) = best {
            out.extend(new[from..from + skip].iter().cloned().map(Difference::Added));
            out.push(Difference::Changed { old: a, new: b });
            from += skip + 1;
        } else {
            out.push(Difference::Removed(o.clone()));
        }
    }
    out.extend(new[from..].iter().cloned().map(Difference::Added));
}

pub fn compare(old: &str, new: &str) -> Comparison {
    let (a, b) = (sentences(old), sentences(new));
    let mut out = Comparison::default();
    for op in capture_diff_slices(Algorithm::Patience, &a, &b) {
        match op {
            DiffOp::Equal { len, .. } => out.same += len,
            DiffOp::Delete { old_index, old_len, .. } => {
                out.differences.extend(a[old_index..old_index + old_len].iter().cloned().map(Difference::Removed));
            }
            DiffOp::Insert { new_index, new_len, .. } => {
                out.differences.extend(b[new_index..new_index + new_len].iter().cloned().map(Difference::Added));
            }
            DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                let (o, n) = (&a[old_index..old_index + old_len], &b[new_index..new_index + new_len]);
                replaced(o, n, &mut out.differences);
            }
        }
    }
    out
}

/// Từng chỗ sửa `(cũ, mới)` theo từ, không tính khoảng trắng.
pub fn edits(old: &str, new: &str) -> Vec<(String, String)> {
    let words = |t: &str| t.split_whitespace().map(String::from).collect::<Vec<_>>();
    let (a, b) = (words(old), words(new));
    let mut out = vec![];
    for op in capture_diff_slices(Algorithm::Myers, &a, &b) {
        let (tag, from, to) = op.as_tag_tuple();
        if tag != similar::DiffTag::Equal {
            out.push((a[from].join(" "), b[to].join(" ")));
        }
    }
    out
}

/// Bản chữ của phần so sánh, để đưa cho model hoặc lưu thành Word.
pub fn as_markdown(c: &Comparison, labels: [&str; 5]) -> String {
    let [changed, was, now, removed, added] = labels;
    let text = |p: &[Piece]| {
        let mark = |(t, c): &Piece| {
            let (inner, tail) = (t.trim(), t.len() - t.trim_end().len());
            let head = t.len() - t.trim_start().len();
            if *c && !inner.is_empty() {
                format!("{}**{inner}**{}", &t[..head], &t[t.len() - tail..])
            } else {
                t.clone()
            }
        };
        p.iter().map(mark).collect::<String>()
    };
    let line = |(n, d): (usize, &Difference)| match d {
        Difference::Changed { old, new } => {
            format!("{n}. {changed}\n\n   {was}: {}\n\n   {now}: {}", text(old), text(new))
        }
        Difference::Removed(t) => format!("{n}. {removed}: {t}"),
        Difference::Added(t) => format!("{n}. {added}: {t}"),
    };
    (1..).zip(&c.differences).map(line).collect::<Vec<_>>().join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_edit_is_found_and_nothing_else() {
        let old = "HỢP ĐỒNG MUA BÁN\nĐiều 1. Giá trị hợp đồng là 500.000.000 đồng. Thanh toán trong 30 ngày.\nĐiều 2. Bảo hành 12 tháng.\nĐiều 3. Tranh chấp giải quyết tại TP. Hồ Chí Minh.";
        let new = "HỢP ĐỒNG MUA BÁN\nĐiều 1. Giá trị hợp đồng là 550.000.000 đồng. Thanh toán trong 30 ngày.\nĐiều 2. Bảo hành 12 tháng.\nĐiều 3. Tranh chấp giải quyết tại TP. Hồ Chí Minh.\nĐiều 4. Bên B chịu phí vận chuyển.";
        let c = compare(old, new);
        assert_eq!(c.differences.len(), 2, "{c:?}");
        let Difference::Changed { old: a, new: b } = &c.differences[0] else { panic!("{c:?}") };
        let changed = |p: &[Piece]| p.iter().filter(|p| p.1).map(|p| p.0.trim().to_string()).collect::<Vec<_>>();
        assert_eq!((changed(a), changed(b)), (vec!["500.000.000".into()], vec!["550.000.000".into()]));
        assert_eq!(c.differences[1], Difference::Added("Điều 4. Bên B chịu phí vận chuyển.".into()));
        let text = as_markdown(&c, ["Sửa", "Cũ", "Mới", "Bỏ", "Thêm"]);
        assert!(text.contains("là **500.000.000** đồng") && text.contains("2. Thêm: Điều 4."), "{text}");
        assert!(compare(old, old).differences.is_empty());
    }

    #[test]
    fn line_wrapping_is_not_a_difference() {
        let a = "Bên A giao hàng cho Bên B trong vòng mười lăm ngày làm việc.";
        assert!(compare(a, "Bên A giao hàng cho Bên B\ntrong vòng mười lăm\nngày làm việc.").differences.is_empty());
    }
}
