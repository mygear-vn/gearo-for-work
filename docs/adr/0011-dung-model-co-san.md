# ADR 0011: Dùng model đã có trên máy

Trạng thái: chấp nhận, 30/12/2026

## Quyết định

- Khi mở và khi vào trang Models, lõi tìm file GGUF trong các thư mục model của Ollama, LM Studio, Jan, GPT4All, llama.cpp, Hugging Face và của chính Gearo. Chỉ đọc phần đầu file.
- Người dùng bấm một lần là dùng. Lõi tính SHA-256, chọn làm model đang dùng và đọc file tại chỗ: không sao chép, không tốn thêm ổ đĩa. Gỡ khỏi Gearo không xóa file của ứng dụng khác.
- File trùng SHA-256 với danh mục được nhận đúng tên, giấy phép và không bị mời tải lại.
- Không tự chọn model mà không hỏi: file do ứng dụng khác tải, Gearo chưa biết nguồn và giấy phép. Engine vẫn đọc file trong sandbox không mạng.
- Không quét Desktop, Tài liệu, Tải về và ổ ngoài, vì macOS sẽ hỏi quyền. File ở đó thì thêm bằng nút Chọn file GGUF.

## Bỏ qua

- Model MLX và safetensors: llama.cpp không đọc được.
- Model tìm kiếm (embedding, rerank), phần đọc ảnh (mmproj), phần tăng tốc MTP, model chia nhiều file, bản gpt-oss riêng của Ollama.
- Model Ollama dùng kiến trúc riêng khác có thể hiện trong danh sách nhưng không nạp được; khi đó app báo lỗi.
