# Lộ trình

| Mốc | Nội dung | Trạng thái |
|---|---|---|
| M0 | Thiết kế, ADR, mô hình đe dọa | Xong |
| M1 | Chat ngoại tuyến với GGUF, quản lý model, giao diện GPUI | Chạy trên macOS Apple Silicon. Còn: gõ bằng bộ gõ thật, Linux, Windows |
| M2 | Đọc PDF, DOCX, XLSX, PPTX, ảnh; tìm kiếm có trích dẫn | Chưa bắt đầu |
| M3 | Agent có cấp quyền từng việc, nhật ký, hoàn tác | Chưa bắt đầu |
| M4 | Ghi âm cuộc họp, nhận dạng và đọc tiếng Việt, tạo ảnh qua ComfyUI | Chưa bắt đầu |
| M5 | Bộ cài đã ký, cập nhật, hỗ trợ | Chưa bắt đầu |

## Việc còn lại của M1

1. Thử gõ tiếng Việt theo [hướng dẫn](docs/thu-tay.md). Kết quả quyết định ADR 0003.
2. Kênh engine cho Windows, rồi biên dịch và thử trên máy Windows x64.
3. Biên dịch và chạy trên Linux x64 và ARM64 (GB10), chặn mạng engine bằng cơ chế của hệ điều hành.
4. Build shader Metal sẵn trên máy có Xcode để lần mở đầu tiên nhanh hơn.
