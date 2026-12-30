# Lộ trình

| Mốc | Nội dung | Trạng thái |
|---|---|---|
| M0 | Thiết kế, ADR, mô hình đe dọa | Xong |
| M1 | Chat ngoại tuyến với GGUF, chọn engine và model theo máy, giao diện native | macOS (SwiftUI) chạy được. Còn: gõ bằng bộ gõ thật, WinUI 3, thử Linux |
| M2 | Đọc PDF, DOCX, XLSX, PPTX, ảnh; tìm kiếm có trích dẫn | Hỏi đáp có trích dẫn, bản quét, ảnh và không gian làm việc chạy được trên macOS. Còn: thử với bản quét thật, tìm theo nghĩa, giao diện và nhận dạng chữ trên Linux |
| M3 | Agent có cấp quyền từng việc, nhật ký, hoàn tác | Đọc, sắp xếp, đổi tên và tạo file Word, Excel, ghi chú trong thư mục được giao chạy được trên macOS. Còn: việc lặp lại theo lịch, giao diện Linux |
| M3b | Công cụ văn phòng và làm việc nhóm | Chạy được trên macOS: 14 công cụ, mẫu riêng, việc cần làm, so sánh văn bản, mở cho nhóm qua Tailscale. Còn: Cloudflare Tunnel với tên miền riêng, nhiều người trả lời cùng lúc, sửa chung tài liệu, giao diện Linux |
| M4 | Ghi âm cuộc họp, nhận dạng và đọc tiếng Việt, tạo ảnh qua ComfyUI | Ghi âm trong app, chuyển thành chữ và viết biên bản chạy được trên macOS 26 trở lên. Còn: thử với cuộc họp và micro thật, ghi âm thanh của máy khi họp trực tuyến, phân biệt người nói, đọc thành tiếng, tạo ảnh |
| M5 | Bộ cài đã ký, cập nhật, hỗ trợ | Chưa bắt đầu |

## Việc còn lại của M1

1. Thử gõ tiếng Việt theo [hướng dẫn](docs/thu-tay.md) trên app macOS và Linux.
2. Giao diện WinUI 3 dùng lại `gearo-core`; cần máy Windows để viết và thử.
3. Biên dịch và chạy trên Linux x64 và ARM64 (GB10), thử engine CUDA và Vulkan, chặn mạng engine bằng cơ chế của hệ điều hành.
4. Thêm [chuyển động chung](docs/chuyen-dong.md) vào giao diện GPUI trên Linux.
5. Chữ ký và công chứng của Apple: kịch bản đã có, còn thiếu tài khoản nhà phát triển trả phí, xem [phát hành](docs/phat-hanh.md).
