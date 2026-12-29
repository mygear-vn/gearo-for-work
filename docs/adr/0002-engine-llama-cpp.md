# ADR 0002: Chạy model bằng llama-server ở tiến trình riêng, qua Unix socket

Trạng thái: chấp nhận, 28/12/2026

**Quyết định.** Dùng bản phát hành chính thức `llama-server` của llama.cpp (MIT), khóa phiên bản và SHA-256. Mỗi lần chạy có thư mục tạm 0700, một Unix socket và một khóa API đọc từ file 0600. Trên macOS, tiến trình chạy trong `sandbox-exec`: cấm mạng IP, cấm đọc `/Users` và `/Volumes` ngoài engine và model.

**Vì sao không liên kết thẳng thư viện.** Engine lỗi hoặc hết bộ nhớ chỉ làm chết tiến trình con; giao diện và lịch sử vẫn còn. Đã thử `kill -9` và ứng dụng phục hồi.

**Giới hạn đã biết.**
- Linux: engine không mở cổng IP nhưng hệ điều hành chưa chặn mạng. Giao diện nói rõ điều này. Cần Landlock hoặc namespace.
- Windows: service chưa biên dịch được (`compile_error!`). `llama-server` trên Windows cần kênh khác: 127.0.0.1 với cổng ngẫu nhiên và khóa API, hoặc named pipe nếu upstream hỗ trợ. Đây là việc phải làm trước khi thử Windows.
- `sandbox-exec` bị Apple đánh dấu lỗi thời nhưng vẫn chạy trên macOS 27.
