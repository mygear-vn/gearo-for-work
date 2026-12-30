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

### Engine theo máy

1. Mở Models. Dòng đầu phải đúng tên GPU và kiểu bộ nhớ. GB10 phải ghi bộ nhớ dùng chung, không phải "không có GPU".
2. Tải engine được ghi là hợp nhất: CUDA cho NVIDIA, Vulkan cho AMD và Intel. App thử engine ngay sau khi cài; nếu nó bị gỡ và báo không chạy được thì chép lại câu báo lỗi.
3. Gửi một câu, xem mục Models: phải ghi "chạy trên GPU". Ghi lại token/s dưới câu trả lời.
4. Chọn lần lượt các engine còn lại và lặp lại bước 3.

## App macOS

- Bấm Tải ở màn hình đầu, tạm dừng, tiếp tục, đợi cài xong rồi gửi một câu.
- Bật Giảm chuyển động trong Cài đặt hệ thống: tin mới chỉ hiện dần, không trồi lên.
- Đổi cỡ chữ 125, 150, 200%: chữ trò chuyện và ô nhập to lên, không bị cắt.

- Mục Tài liệu: kéo một file PDF và một thư mục vào, đợi đọc xong, hỏi một câu có trong file. Bấm nguồn dưới câu trả lời, so với trang trong file gốc.
- Thêm một hợp đồng quét bằng máy scan và một ảnh chụp bằng điện thoại. Lần đầu đợi một đến hai phút. So số tiền, ngày tháng, mã số trong đoạn trích với bản gốc; ghi lại chỗ sai.
- Thêm một bản quét dài, bấm Dừng giữa chừng: file đó không được xuất hiện trong danh sách.
- Thêm một file ghi âm cuộc họp thật (cần macOS 26, có tiếng Việt trong Cài đặt hệ thống, Bàn phím, Đọc chính tả). Bấm Xem chữ và so vài đoạn với bản ghi.
- Bấm Viết biên bản. So quyết định, người phụ trách và hạn với cuộc họp; bấm số nguồn để xem đoạn và phút giây.
- Thêm một file dài, bấm Dừng giữa chừng: file đó không được xuất hiện trong danh sách.
- Bấm Ghi âm cuộc họp và cho phép dùng micro. Chấm cam của macOS và thanh đang ghi phải hiện; nói vài câu, thanh mức âm phải nhảy. Bấm Tạm dừng: chấm cam phải tắt. Ghi tiếp rồi Dừng và lưu: bản ghi phải vào danh sách và Xem chữ phải có cả hai phần.
- Đang ghi thì rút tai nghe hoặc đổi micro: phải ghi tiếp, hoặc tạm dừng kèm thông báo. Đậy nắp máy rồi mở lại cũng vậy.
- Tắt quyền micro trong Cài đặt hệ thống rồi bấm ghi: phải hiện thông báo kèm nút mở đúng chỗ bật lại.
- Đang ghi thì thoát app và chọn Dừng ghi và thoát: mở lại app, bản ghi phải tự được đọc.
- Ở nút không gian làm việc: tạo, đổi tên, chuyển qua lại, xóa. Trò chuyện và tài liệu của không gian này không được hiện ở không gian kia.

## Công cụ, việc cần làm và nhóm

- Mở Công cụ, chọn Rút việc cần làm, dán một email thật rồi bấm Bắt đầu. Bấm Đưa vào việc cần làm; so tên người và hạn với email. Lưu thành Excel và mở bằng Microsoft Excel.
- Ở Tài liệu, thêm hai bản của cùng một hợp đồng. Bấm nút ba chấm ở bản mới, So với bản cũ, chọn bản cũ. Tự tìm vài chỗ khác trong file gốc và xem có đủ không.
- Mở Nhóm, bật một không gian không có tài liệu riêng, mở qua Tailscale, thêm một người và gửi liên kết mời. Từ máy khác trong mạng Tailscale, mở liên kết và hỏi một câu.
- Trên điện thoại, mở liên kết mời, dùng Viết email, thêm một việc. Việc đó phải hiện trong app.
- Mở qua Cloudflare Tunnel, tắt Wi-Fi của điện thoại rồi vào bằng mạng di động.
- Cấp mã mới cho một người đang vào: trang của họ phải đòi mã lại. Thoát app: trang phải báo mất kết nối.

## Trình đọc màn hình

Bật VoiceOver, NVDA hoặc Orca. Dùng Tab đi hết các nút; mỗi nút phải đọc tên. Gửi một tin; "Đang nạp model" và lỗi phải được đọc lên.

## Màn hình

Kéo cửa sổ giữa hai màn hình khác tỷ lệ; chữ phải nét ở cả hai. Lặp lại qua máy ảo, điều khiển từ xa và máy chỉ có GPU tích hợp.
