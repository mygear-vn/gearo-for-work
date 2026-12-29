# ADR 0006: Engine và model cho từng loại máy, vòng hai

Trạng thái: chấp nhận, 29/12/2026

## Quyết định

1. Giữ llama.cpp b13368 làm engine duy nhất đi kèm.
2. Dùng phần tăng tốc MTP chính thức của ggml-org cho Gemma 4 và Qwen 4. Model không có MTP dùng `ngram-simple`.
3. Thêm hai model: Qwen 4 35B MoE và Qwen3 14B.

## Số đo trên Apple M1, 16 GB, macOS 27.0

Máy đang mở các ứng dụng khác nên các lần đo lệch nhau tới khoảng 20%. Nhiệt độ 0, ngữ cảnh 8192, tối đa 220 token, mỗi ca hai lần.

| Cấu hình | Viết mới | Chép và sửa văn bản |
|---|---|---|
| Gemma 4 E4B, không tăng tốc | 15,7–17,3 token/s | 16,0–16,8 |
| Gemma 4 E4B, MTP Q4_0, đoán 3 token (**chọn**) | 24,8–24,9 | 47,6–48,3 |
| Gemma 4 E4B, MTP Q8_0, đoán 2 token | 22,9–23,1 | 35,5–35,7 |
| Gemma 4 E4B, MTP Q4_0, đoán 2 token | 21,6–23,3 | 31,8–35,9 |
| Qwen3 8B, không tăng tốc | 9,1–10,6 | 9,9–10,0 |
| Qwen3 8B, `ngram-simple` | 10,0–10,1 | 15,7–16,7 |
| Qwen3 8B bản MLX 4-bit chính thức, mlx-lm 0.32.2 | 11,9–12,1 | 11,4–12,4 |

Đọc câu hỏi 512 token, Qwen3 8B: llama.cpp 101 token/s, MLX 96. llama.cpp b13793 (mới nhất) không nhanh hơn b13368. Trong app, với cách lấy mẫu mặc định: 20 token/s khi viết mới, 29 khi trả lời theo tài liệu, trước đó khoảng 16.

`ngram-mod` cho số rất cao ở lần chạy thứ hai của cùng câu hỏi vì nó nhớ câu trả lời trước; không tính là nhanh hơn.

## Từng loại máy

| Máy | Engine trong app | Lựa chọn khác đã xem |
|---|---|---|
| Mac M1–M4 | llama.cpp Metal + MTP | MLX nhanh hơn khoảng 20% khi viết mới trên M1 nhưng cần Python hoặc một engine thứ hai, và không có đường sandbox sẵn |
| Mac M5 | llama.cpp Metal | Bản này đã có mã dùng Metal tensor. Các bài đo công bố nghiêng về MLX. CHƯA KIỂM THỬ, nên đo lại khi có máy |
| GB10, bộ nhớ hợp nhất | llama.cpp CUDA 13 | Một người dùng: llama.cpp ngang hoặc hơn vLLM, SGLang ([SiliconBench](https://arxiv.org/pdf/2609.19169)). Nhiều người dùng cùng lúc: vLLM và SGLang hơn rõ, hợp với bản máy chủ sau này |
| NVIDIA x64 | llama.cpp CUDA 13 hoặc 12 | vLLM, SGLang khi phục vụ nhiều người |
| AMD, gồm Strix Halo | llama.cpp Vulkan | Phoronix đo Vulkan nhanh hơn ROCm 7.0 khi đọc câu hỏi trên Strix Halo |
| Intel | llama.cpp Vulkan | OpenVINO và SYCL có bản dựng sẵn, chưa thử được |
| Snapdragon | llama.cpp OpenCL Adreno | NPU Hexagon còn thử nghiệm |

Chỉ hàng Mac M1 được đo ở đây. Các hàng khác dựa trên tài liệu công bố.

Qwen 4, Qwen3 14B và MTP của các model khác ngoài E4B CHƯA CHẠY THẬT: máy phát triển không đủ bộ nhớ hoặc ổ đĩa. Nếu phần MTP không nạp được, app ghi nhật ký và chạy tiếp không có nó; đường này đã thử bằng một file hỏng.
