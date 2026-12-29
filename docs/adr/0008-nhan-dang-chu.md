# ADR 0008: Nhận dạng chữ trong bản quét và ảnh

Trạng thái: chấp nhận, 29/12/2026. Chỉ macOS.

## Quyết định

- Dùng Vision có sẵn trong macOS: đọc được tiếng Việt, chạy trên máy, không tải thêm model, không thêm giấy phép.
- Gọi Vision từ `gearo-ocr`, một chương trình Swift 100 KB nằm cạnh lõi. Gọi thẳng từ Rust cần mã `unsafe`, mà dự án cấm `unsafe` ở mọi crate.
- Mỗi file một tiến trình, trong cùng loại sandbox với engine: không mạng, chỉ đọc đúng file đó. Vision cần một bộ đệm trong thư mục người dùng; app trỏ nó về `cache/scan` trong thư mục dữ liệu của app để không phải mở quyền đọc thư mục thật.
- Chỉ nhận dạng trang PDF có dưới 40 chữ và số ở lớp chữ. Trang có lớp chữ giữ nguyên, vì chính xác hơn.
- Trích dẫn ghi rõ "trang 3, bản quét" hoặc "chữ trong ảnh" để người dùng biết cần đối chiếu.
- Trang đặt ngang hoặc ngược được đọc lại đúng chiều. Trang quét lệch được nắn trước khi ghép hàng, để số tiền không rời khỏi tên hàng.

## Số đo trên Apple M1, macOS 27.0, bản quét giả lập từ dữ liệu test

| Phép đo | Kết quả |
|---|---|
| Lần đầu trên máy, trang đầu tiên | 65–95 giây, do macOS chuẩn bị model cho Neural Engine |
| Các lần sau | 30 trang trong 9,7 giây |
| Số từ đọc đúng cả dấu, 6 phông, 4 cỡ chữ | khoảng 95%; lỗi chủ yếu là sai dấu |
| Số tiền, ngày, mã số trong hai trang hợp đồng thử | 42/42 đúng |
| Bảng nén JPEG | ô chỉ có một chữ số có lúc bị bỏ sót, ví dụ cột số thứ tự và số lượng |

Đã thử và bỏ vì không tốt hơn: phóng to 1,25–2,5 lần, đọc ngược 180°, chọn kết quả theo độ tin cậy.

Chưa thử với bản quét thật từ máy scan, ảnh chụp bằng điện thoại, chữ viết tay, con dấu đè chữ, và macOS 15, 26.

## Ổ đĩa gần đầy

Khi ổ đĩa còn khoảng 10 GB (đầy 95%), macOS liên tục dọn bộ đệm: lần mở nào cũng phải chuẩn bị lại hơn một phút và khoảng một nửa số lần hỏng. Live Text của Apple trên cùng máy cũng chậm như vậy. Giải phóng để còn 21 GB thì hết. App thử lại tối đa ba lần, giữ các trang đã đọc, và nhắc giải phóng ổ đĩa nếu vẫn hỏng.

## Linux

Vision không có trên Linux. Khi làm, ứng viên là Tesseract hoặc PaddleOCR; cần đo tiếng Việt trước khi chọn.
