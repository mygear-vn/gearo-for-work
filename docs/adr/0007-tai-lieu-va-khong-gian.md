# ADR 0007: Không gian làm việc và hỏi đáp trên tài liệu

Trạng thái: chấp nhận, 29/12/2026

- **Không gian làm việc** tách cuộc trò chuyện và tài liệu theo phòng ban hoặc dự án. Điều kiện không gian nằm ngay trong câu truy vấn tìm kiếm. Đây là cách sắp xếp trong một tài khoản máy tính, không phải phân quyền giữa nhiều người.
- **Đọc file trong tiến trình con.** `gearo-core --read-document` đọc đúng một file; trên macOS có sandbox chặn mạng và mọi file khác. Giới hạn 100 MB, 20 MB chữ, 120 giây. Linux và Windows mới có tiến trình riêng, chưa có sandbox.
- **Tìm theo từ bằng SQLite FTS5**, chưa dùng embedding: không tải thêm model, không tốn RAM, có kết quả ngay. Mỗi tiếng là một từ khóa, cặp tiếng liền nhau tìm thêm dạng cụm, gõ không dấu vẫn tìm được. Nhược điểm: không hiểu từ đồng nghĩa. Bước tiếp theo là thêm embedding khi máy đủ RAM.
- **Đoạn không vượt trang, trang chiếu hay điều khoản**, nên trích dẫn luôn đúng chỗ. Bảng tính lặp lại hàng tiêu đề ở mọi đoạn.
- **Nguồn được lưu kèm câu trả lời.** Giao diện chỉ hiện nguồn mà câu trả lời thật sự dẫn; không dẫn nguồn nào thì nói rõ và liệt kê các đoạn đã đọc.
- Xóa tài liệu là xóa chữ, chỉ mục và phần còn lại trong WAL. Đoạn đã trích trong câu trả lời cũ được giữ lại, và hộp hỏi nói rõ điều đó.
- Nội dung tài liệu là dữ liệu. Model không có công cụ nào nên một tài liệu cài lệnh chỉ có thể làm sai câu trả lời; liên kết trong câu trả lời vẫn phải hỏi trước khi mở.
