//! Giải mã COMPOUND_TEXT mà IBus gửi qua XIM trên X11 (zed-industries/gpui#220).
//! Thuần tính toán nên chạy được trên mọi hệ điều hành.

#[test]
fn trailing_letters_survive() {
    for (word, accented) in [("ếng", "ế"), ("ệt", "ệ"), ("ời", "ờ"), ("ường", "ườ")] {
        let mut bytes = b"\x1b%G".to_vec();
        bytes.extend(accented.bytes());
        bytes.extend(b"\x1b%@");
        bytes.extend(word[accented.len()..].bytes());
        assert_eq!(xim_ctext::compound_text_to_utf8(&bytes).unwrap(), word);
    }
}
