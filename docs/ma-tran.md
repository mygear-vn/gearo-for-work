# Ma trận chức năng và nền tảng

Cập nhật 30/12/2026. PASS nghĩa là đã chạy thật và quan sát được kết quả.

| Hạng mục | macOS Apple Silicon | Linux x64 | Linux ARM64 (GB10) | Windows x64, ARM64 |
|---|---|---|---|---|
| Giao diện | SwiftUI: PASS | GPUI: CHƯA KIỂM THỬ | GPUI: CHƯA KIỂM THỬ | WinUI 3: chưa viết |
| Biên dịch lõi `gearo-core` | PASS | CHƯA KIỂM THỬ | CHƯA KIỂM THỬ | CHƯA KIỂM THỬ |
| Chat ngoại tuyến, stream, dừng, sửa, lưu, mở lại | PASS | CHƯA KIỂM THỬ | CHƯA KIỂM THỬ | Chưa có giao diện |
| Tải engine, model, SHA-256, tải tiếp | PASS; trong app SwiftUI đã bấm tải phần tăng tốc 59 MB, chưa thử tạm dừng và tiếp tục | CHƯA KIỂM THỬ | CHƯA KIỂM THỬ | CHƯA KIỂM THỬ |
| Lõi sập: báo lỗi, engine tắt theo, khởi động lại | PASS | CHƯA KIỂM THỬ | CHƯA KIỂM THỬ | CHƯA KIỂM THỬ |
| Tăng tốc MTP, và bỏ qua khi file hỏng | PASS với Gemma 4 E4B | CHƯA KIỂM THỬ | CHƯA KIỂM THỬ | CHƯA KIỂM THỬ |
| Không gian làm việc tách trò chuyện và tài liệu | PASS | Lõi có, giao diện chưa | Lõi có, giao diện chưa | Chưa có giao diện |
| Hỏi đáp có trích dẫn trên PDF, DOCX, XLSX, PPTX | PASS với tài liệu mẫu | Lõi có, giao diện chưa | Lõi có, giao diện chưa | Chưa có giao diện |
| Bản quét và ảnh: nhận dạng tiếng Việt, tiến độ, dừng, thử lại | PASS với bản quét giả lập; bản quét thật CHƯA KIỂM THỬ | Chưa làm | Chưa làm | Chưa làm |
| Ghi âm: nhận dạng tiếng Việt, mốc phút giây, tiến độ, dừng | PASS với giọng đọc máy; cuộc họp thật CHƯA KIỂM THỬ | Chưa làm | Chưa làm | Chưa làm |
| Biên bản từ ghi âm, có trích dẫn | PASS qua lõi với Gemma 4 E4B và dữ liệu test, gồm bấm nút trong app | Chưa làm | Chưa làm | Chưa làm |
| Ghi âm trong app: ghi, tạm dừng, lưu, còn bản ghi khi app tắt đột ngột | PASS với file test đóng vai micro; micro thật CHƯA KIỂM THỬ | Chưa làm | Chưa làm | Chưa làm |
| Tìm và dùng model của ứng dụng khác | PASS với kho Ollama và LM Studio dựng lại, model thật; Jan, GPT4All CHƯA KIỂM THỬ | Lõi có, giao diện chưa | Lõi có, giao diện chưa | Chưa có giao diện |
| Trợ lý với file: duyệt từng việc, hoàn tác, tạo Word và Excel | PASS với Gemma 4 E4B và dữ liệu test; mở bằng Microsoft Office CHƯA KIỂM THỬ | Lõi có, giao diện chưa | Lõi có, giao diện chưa | Chưa có giao diện |
| 14 công cụ văn phòng, mẫu tự viết | PASS qua lõi với Gemma 4 E4B; trong app đã chạy Rút việc cần làm | Lõi có, giao diện chưa | Lõi có, giao diện chưa | Chưa có giao diện |
| Việc cần làm, so sánh hai bản tài liệu | PASS | Lõi có, giao diện chưa | Lõi có, giao diện chưa | Chưa có giao diện |
| Mở cho nhóm trên chính máy đó | PASS, hai thành viên và chủ máy hỏi cùng lúc | Lõi có, giao diện chưa | Lõi có, giao diện chưa | Chưa có giao diện |
| Mở cho nhóm qua Tailscale | PASS khi gọi địa chỉ Tailscale từ chính máy đó; vào từ máy khác CHƯA KIỂM THỬ | CHƯA KIỂM THỬ | CHƯA KIỂM THỬ | CHƯA KIỂM THỬ |
| Mở cho nhóm qua Cloudflare Tunnel | CHƯA KIỂM THỬ: cloudflared nối được nhưng địa chỉ tạm không vào được, kể cả khi chạy cloudflared riêng | CHƯA KIỂM THỬ | CHƯA KIỂM THỬ | CHƯA KIỂM THỬ |
| Kéo thả file, hộp chọn file, tạo và xóa không gian bằng chuột | CHƯA KIỂM THỬ | | | |
| Hệ điều hành chặn mạng của engine | PASS | Chưa làm | Chưa làm | Chưa làm |
| Nền tối và sáng | PASS | CHƯA KIỂM THỬ | CHƯA KIỂM THỬ | Chưa có giao diện |
| Cỡ chữ 200% trong app SwiftUI | PASS | | | |
| Return gửi, Shift+Return xuống dòng, chữ đang soạn được chốt đúng | PASS bằng test tự động | CHƯA KIỂM THỬ | CHƯA KIỂM THỬ | Chưa có giao diện |
| Gõ tiếng Việt bằng bộ gõ thật (Telex, VNI) | CHƯA KIỂM THỬ | CHƯA KIỂM THỬ | CHƯA KIỂM THỬ | CHƯA KIỂM THỬ |
| Cây trợ năng có tên và vai trò | PASS | CHƯA KIỂM THỬ | CHƯA KIỂM THỬ | Chưa có giao diện |
| Nghe thử bằng trình đọc màn hình | CHƯA KIỂM THỬ | CHƯA KIỂM THỬ | CHƯA KIỂM THỬ | CHƯA KIỂM THỬ |
| Giảm chuyển động | CHƯA KIỂM THỬ | Chưa có chuyển động | Chưa có chuyển động | Chưa có giao diện |

## Engine theo máy

| Engine llama.cpp b13368 | Chọn đúng (test với dữ liệu máy mẫu) | Chạy thật |
|---|---|---|
| macOS ARM64, Metal | PASS | PASS trên M1 16 GB |
| Linux x64: CUDA 13, CUDA 12, Vulkan, CPU | PASS | CHƯA KIỂM THỬ |
| Linux ARM64: CUDA 13 (GB10), Vulkan, CPU | PASS | CHƯA KIỂM THỬ |
| Windows x64: CUDA 13, CUDA 12, Vulkan, CPU | PASS | CHƯA KIỂM THỬ |
| Windows ARM64: CUDA 13, OpenCL Adreno, Vulkan, CPU | PASS | CHƯA KIỂM THỬ |

Chưa hỗ trợ: Mac Intel (llama.cpp không phát hành bản này), ROCm, SYCL, OpenVINO, NPU, MLX (lý do ở [ADR 0006](adr/0006-engine-model-theo-may.md)), và nối tới Ollama, vLLM hay LM Studio có sẵn.

Cách tự thử các ô còn trống: [thu-tay.md](thu-tay.md).
