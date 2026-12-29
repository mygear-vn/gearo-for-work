# Hướng dẫn thử tay

Ghi lại hệ điều hành, bộ gõ và phiên bản, kiểu gõ, kết quả từng dòng. Sai ở dòng nào thì chép nguyên văn chữ hiện ra.

## Gõ tiếng Việt

Mở app, bấm vào ô nhập tin. Chưa có model thì ô nhập chưa hiện, hãy cài model nhỏ nhất trước.

| # | Làm | Phải thấy |
|---|---|---|
| 1 | Telex, gõ nhanh: `tieengs vieetj nguwowif dduwowngf` | tiếng việt người đường |
| 2 | VNI, gõ nhanh: `tie61ng vie65t ngu7o72i d9u7o72ng` | tiếng việt người đường |
| 3 | Gõ "tiếng", đưa con trỏ vào sau "ti", thêm một chữ | Chỉ chỗ đó đổi |
| 4 | Gõ `hoafs` | hoá hoặc hóa, tùy cài đặt bộ gõ |
| 5 | Gõ "đường", xóa lùi 3 lần rồi gõ lại | Không sót, không lặp chữ |
| 6 | Bôi đen cả câu, gõ `chaof` | chào, câu cũ biến mất |
| 7 | Gõ "tiếng việt", bấm Hoàn tác nhiều lần, rồi Làm lại | Về đúng chữ cũ, không vỡ dấu |
| 8 | Gõ `tieengs` rồi bấm Enter ngay | Bộ gõ có gạch chân: Enter chỉ chốt chữ. OpenKey, EVKey, Unikey: gửi đúng "tiếng" |
| 9 | Đang gõ dở thì bấm sang app khác rồi quay lại | Không mất, không lặp chữ |

Bộ gõ cần thử: macOS có sẵn, OpenKey hoặc EVKey. Windows có sẵn, Unikey, EVKey. Linux fcitx5 và ibus, mỗi loại trên X11 và Wayland.

## Linux

Cài Rust và gói phát triển của Wayland, X11, xkbcommon, fontconfig, Vulkan, rồi:

```bash
cargo test --workspace --locked
```

```bash
cargo run --release -p gfw-desktop
```

Trên GB10, xem mục Models khi đang trả lời: phải ghi "chạy trên GPU". Danh mục hiện chỉ có bản engine CPU cho Linux ARM64, nên nhiều khả năng sẽ ghi "chạy trên CPU".

## Trình đọc màn hình

Bật VoiceOver, NVDA hoặc Orca. Dùng Tab đi hết các nút; mỗi nút phải đọc tên. Gửi một tin; "Đang nạp model" và lỗi phải được đọc lên.

## Màn hình

Kéo cửa sổ giữa hai màn hình khác tỷ lệ; chữ phải nét ở cả hai. Lặp lại qua máy ảo, điều khiển từ xa và máy chỉ có GPU tích hợp.
