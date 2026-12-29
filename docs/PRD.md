# PRD: MYGEAR Gearo for Work

**Cho ai.** Cá nhân, nhân viên văn phòng và doanh nghiệp Việt Nam muốn dùng AI mà không gửi dữ liệu lên cloud. Người dùng không cần biết GGUF hay lượng tử hóa là gì.

**Nguyên tắc.** Chạy trên máy trước. Hỏi trước khi tải hoặc xóa. Không nút giả, không kết quả giả. Lỗi nói chuyện gì xảy ra và làm gì tiếp.

## M1: người dùng làm được gì

1. Mở app, thấy cấu hình máy và model hợp với máy, bấm một nút để tải cả bộ chạy lẫn model.
2. Đặt câu hỏi, xem chữ hiện dần, dừng giữa chừng, trả lời lại, sửa tin đã gửi.
3. Rút mạng vẫn dùng được. Đóng mở lại còn lịch sử.
4. Đổi model, xóa model, thêm file GGUF có sẵn.
5. Khóa mạng, đổi ngôn ngữ, màu nền, cỡ chữ, xem nhật ký hoạt động.

## Giao diện

macOS dùng SwiftUI, Windows dùng WinUI 3, Linux dùng GPUI. Bố cục và chuyển động gần nhau, thành phần theo từng hệ điều hành, xem [chuyen-dong.md](chuyen-dong.md).

## Bố cục

```
┌──────────────┬───────────────────────────────┐
│ Gearo        │ Tiêu đề            [Model ▾]  │
│ [Trò chuyện] │                               │
│ Lịch sử      │   tin nhắn, bảng, code        │
│              │                               │
│ Models       │ ┌───────────────────────────┐ │
│ Cài đặt      │ │ ô nhập                    │ │
│ Trạng thái   │ └──────────────────── [Gửi] ┘ │
└──────────────┴───────────────────────────────┘
```

Mục Tài liệu, Cuộc họp, Sáng tạo, Workflows chỉ xuất hiện khi chức năng chạy thật.

## Chỉ tiêu

Mở app dưới 1 giây; tiến trình giao diện dưới 300 MB; p95 khung hình dưới 16 ms khi cuộn và stream. Số đo ở [báo cáo QC](bao-cao-qc.md).
