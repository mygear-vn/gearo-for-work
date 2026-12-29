# Bố cục và chuyển động chung

Ba giao diện phải cho cảm giác cùng một sản phẩm. Phần dưới là chung; hình dáng nút, phông chữ, bo góc, vật liệu nền theo từng hệ điều hành.

## Bố cục

- Thanh bên trái 250 pt (200–360): nút tạo cuộc trò chuyện, lịch sử, rồi Models, Cài đặt và dòng trạng thái ở đáy.
- Khung chính: tiêu đề và menu chọn model ở trên. Cột nội dung rộng tối đa 760 pt, ô nhập cùng bề rộng.
- Nút Gửi và Dừng là một nút, luôn cùng chỗ.
- Đỏ MYGEAR `#D02915` chỉ dùng cho hành động chính và viền ô nhập đang chọn. Phần còn lại theo màu hệ thống.

## Chuyển động

| Lúc | Chuyển động | Thời gian |
|---|---|---|
| Đổi trang | Hiện dần, chồng lên nhau | 180 ms, chậm dần |
| Tin nhắn mới, cuộn xuống cuối | Trồi lên 8 pt và hiện dần | 280 ms, lò xo không nảy |
| Gửi đổi thành Dừng, đã sao chép | Biểu tượng thay nhau | 150 ms, chậm dần |
| Thanh báo lỗi | Trượt từ mép trên | 180 ms, chậm dần |
| Thanh tiến độ tải | Chạy đều | 200 ms |
| Chữ đang viết | Không có hiệu ứng | |

- Hệ thống bật Giảm chuyển động thì tin nhắn chỉ hiện dần, không dịch chỗ.
- Không có chuyển động lặp khi rảnh.
- Người dùng cuộn lên đọc thì trang đứng yên, và có nút xuống cuối.

## Nằm ở đâu

| Nền tảng | File | Trạng thái |
|---|---|---|
| macOS, SwiftUI | `apps/macos/Sources/GearoForWork/Motion.swift` | Đã làm |
| Windows, WinUI 3 | | Chưa bắt đầu |
| Linux, GPUI | `crates/desktop/src/design` | Bố cục đã có, chuyển động chưa làm |
