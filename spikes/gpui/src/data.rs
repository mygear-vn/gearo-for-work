//! DỮ LIỆU TEST sinh tự động để đo tải. Không phải kết quả AI và không đi vào sản phẩm.

pub const MESSAGES: usize = 10_000;
pub const ROWS: usize = 100_000;
pub const PDF_PAGES: usize = 200;

pub fn message(ix: usize) -> String {
    match ix % 5 {
        0 => format!("[TEST {ix}] Tóm tắt giúp tôi báo cáo doanh thu tháng {}.", ix % 12 + 1),
        1 => format!(
            "[TEST {ix}] Doanh thu **tăng {} %** so với kỳ trước.\n\n- Miền Bắc giữ nhịp ổn định\n- Miền Nam tăng nhanh nhất\n- Chi phí vận chuyển giảm",
            ix % 30
        ),
        2 => format!("[TEST {ix}] {}", "Đoạn văn tiếng Việt có dấu để đo việc xuống dòng và đo chữ. ".repeat(ix % 7 + 1)),
        3 => format!("[TEST {ix}]\n\n```rust\nfn tong(a: u64, b: u64) -> u64 {{\n    a + b + {ix}\n}}\n```\n\nHàm trên cộng hai số."),
        _ => format!("[TEST {ix}]\n\n| Mặt hàng | Số lượng | Giá |\n|---|---:|---:|\n| Bàn phím | {} | 1.250.000 |\n| Chuột | {} | 690.000 |", ix % 90, ix % 40),
    }
}

/// Khoảng 60 KB Markdown gồm đoạn văn, danh sách, code và bảng.
pub fn long_markdown() -> String {
    (0..80)
        .map(|i| {
            let body = message(i).replacen(&format!("[TEST {i}]"), "", 1);
            format!("## Mục {i} (dữ liệu test)\n\n{body}\n\n{}\n\n", "Câu nối tiếp để kéo dài đoạn văn, có đủ dấu thanh. ".repeat(6))
        })
        .collect()
}

/// PDF nhiều trang tự viết, chỉ dùng font chuẩn.
pub fn pdf(pages: usize) -> Vec<u8> {
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    let mut object = |out: &mut Vec<u8>, body: String| {
        offsets.push(out.len());
        let id = offsets.len();
        out.extend(format!("{id} 0 obj\n{body}\nendobj\n").bytes());
    };
    object(&mut out, "<< /Type /Catalog /Pages 2 0 R >>".into());
    let kids: String = (0..pages).map(|i| format!("{} 0 R ", 4 + i * 2)).collect();
    object(&mut out, format!("<< /Type /Pages /Count {pages} /Kids [{kids}] >>"));
    object(&mut out, "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into());
    for p in 0..pages {
        let mut s = format!("BT /F1 24 Tf 60 770 Td (TEST DATA - page {}) Tj ET\n", p + 1);
        for l in 0..45 {
            s += &format!("BT /F1 11 Tf 60 {} Td (Line {l}: generated text for render load {}) Tj ET\n", 735 - l * 15, p * l);
        }
        for b in 0..20 {
            s += &format!("0.{} 0.2 0.1 rg {} 20 18 {} re f\n", b % 9 + 1, 60 + b * 24, 10 + (b * p) % 40);
        }
        object(&mut out, format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>", 5 + p * 2));
        object(&mut out, format!("<< /Length {} >>\nstream\n{s}\nendstream", s.len()));
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).bytes());
    for o in &offsets {
        out.extend(format!("{o:010} 00000 n \n").bytes());
    }
    out.extend(format!("trailer << /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", offsets.len() + 1).bytes());
    out
}
