# Báo cáo QC và hiệu năng

29/12/2026. Apple M1, 16 GB RAM, macOS 27.0 (26A428), màn hình 2560×1440 100 Hz tỷ lệ 1. Rust 1.100.1. Máy đang chạy việc khác lúc đo (load 11–22).

## Ứng dụng, bản phát hành

| Chỉ số | Mục tiêu | Đo được | Đạt |
|---|---|---|---|
| Mở app, từ lúc gọi tới khung hình đầu | < 1 s | 254 và 315 ms khi đã ấm | Có |
| Lần mở đầu sau khi build | < 1 s | 2348, 1118, 1315, 965 ms trên bốn bản build | **Chưa** |
| RAM giao diện (RSS), đang stream | < 300 MB | 117 MB | Có |
| Thời gian dựng khung hình khi chat, p95 | < 16 ms | 4,0 ms (157 khung) và 1,8 ms (313 khung); chậm nhất 22,6 ms | Có |
| CPU khi rảnh | | 0,07 s trong 10 s, cửa sổ đang mở | |

Lần mở đầu chậm nhiều khả năng do biên dịch shader Metal lúc chạy và macOS quét file mới; chưa tách riêng được nguyên nhân. Thử build với Xcode đầy đủ, tắt `runtime-shaders`.

## Tải nặng, bản thử GPUI (`spikes/gpui`, dữ liệu sinh ra để đo)

| Ca | Dựng khung hình p95 | Khoảng cách khung p95 | RSS |
|---|---|---|---|
| Markdown 47 KB trong 12 s | 3,9 ms | 11,1 ms | 119 MB |
| 10.000 tin nhắn, cuộn | 2,8 ms | 13,8 ms | 113 MB |
| Bảng 100.000 dòng, cuộn | 6,6 ms | 13,3 ms | 115 MB |
| PDF 200 trang | 1,4 ms | 10,8 ms | 218 MB |

## Engine, Qwen3 0.6B Q8_0, ngữ cảnh 8192, llama.cpp b13368

29/29 lớp trên GPU, 59–69 token/s, token đầu 81–86 ms khi đã nạp, RSS engine cao nhất 1666 MB. Chưa đo model lớn hơn.

## Nghiệm thu với engine thật (`examples/qc.rs`)

PASS: chat khi khóa ngoại tuyến không có socket IP; nhớ lượt trước; dừng trong 23–29 ms giữ phần đã viết; engine bị `kill -9` rồi phục hồi; báo lỗi tin quá dài; từ chối tải khi khóa mạng; chữ stream khớp bản đã lưu; đóng app trong 54 ms và engine tắt theo; mở lại còn lịch sử.

Tự động: 34 test đạt, clippy không cảnh báo, kiểm tra ranh giới đạt.

## Gõ tiếng Việt

- Mô phỏng giao thức của hai kiểu bộ gõ ("gạch chân" và "xóa lùi rồi gõ lại"): 7/7 đạt.
- Bộ giải mã X11: bản gốc đọc "ếng" thành "ế" (hỏng), bản vá đọc đúng.
- Bộ gõ thật: **CHƯA KIỂM THỬ**. Phím do công cụ tự động gửi không đi qua OpenKey; TextEdit cũng nhận chữ thô y hệt, nên phép thử đó không nói gì về GPUI. Cần người gõ tay theo [thu-tay.md](thu-tay.md).

## Chuỗi cung ứng

- `cargo deny`: giấy phép và nguồn đạt. 796 thư viện, không cái nào chỉ có GPL; MPL-2.0 có 3.
- `cargo audit`: không có lỗ hổng đã biết. Sáu thư viện ngừng bảo trì: `chrono`, `paste`, `ttf-parser`, `zbus_names`, `zvariant`, `zvariant_derive`. `chrono` do `desktop` dùng trực tiếp để in giờ địa phương trong nhật ký; nên thay khi có lựa chọn ổn định.
- Quét secret bằng biểu thức tìm kiếm trước khi commit: không thấy. Gitleaks chỉ cấu hình trong CI, chưa chạy.
- CI chưa chạy lần nào vì repo chưa có remote.
