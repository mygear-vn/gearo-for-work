# ADR 0012: Trợ lý làm việc với file

Trạng thái: chấp nhận, 30/12/2026

## Quyết định

- Người dùng giao một thư mục cho không gian làm việc. Không giao được cả ổ đĩa, thư mục người dùng, thư mục Library hay nơi Gearo để dữ liệu.
- Năm công cụ: đọc file, chuyển hoặc đổi tên, tạo Word, tạo Excel, tạo ghi chú. Không có công cụ xóa, sửa file có sẵn, chạy lệnh hay vào mạng.
- Đọc thì không hỏi. Mỗi thay đổi đều chờ người dùng cho phép; nhiều thay đổi trong một lượt được duyệt chung và bỏ chọn được từng việc. File mới được xem trước đúng nội dung sẽ ghi.
- Lõi kiểm tra mọi đường dẫn, không dựa vào lời dẫn cho model: chỉ đường dẫn tương đối, không "..", không theo liên kết, không file ẩn, không ghi đè, không đổi đuôi file.
- Việc đã làm lưu cùng câu trả lời và ghi vào nhật ký. Hoàn tác được cả sau khi mở lại app. File đã tạo mà người dùng sửa thêm thì được giữ lại.
- Câu trả lời đã đổi file phải hoàn tác trước rồi mới sửa câu hỏi hay trả lời lại được, để không mất nút hoàn tác.
- Danh sách file đưa sẵn vào lời dẫn. Để model tự gọi công cụ xem danh sách thì Gemma 4 E4B hay hỏi lại đường dẫn hoặc lặp.
- Model có thể kể sai việc đã làm. Danh sách việc do lõi ghi mới là đúng, và app nói rõ khi còn việc chưa làm.

## Giới hạn

- Thư mục đang giao thì không tìm trong mục Tài liệu.
- Rất nhiều file thì chỉ một phần danh sách tới được model; file dài chỉ đọc phần đầu, app có báo.
- Xóa cuộc trò chuyện là mất nút hoàn tác của nó; nhật ký vẫn còn.
- File Word không có mẫu theo thể thức riêng của từng đơn vị. File Excel chỉ có một trang, không có công thức.
