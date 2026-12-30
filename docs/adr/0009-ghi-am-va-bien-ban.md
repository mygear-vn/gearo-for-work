# ADR 0009: Ghi âm cuộc họp và biên bản

Trạng thái: chấp nhận, 29/12/2026. Chỉ macOS 26 trở lên.

## Quyết định

- Dùng `DictationTranscriber` trong framework Speech của macOS: có tiếng Việt, chạy trên máy, không tải thêm model. `SpeechTranscriber` mới hơn nhưng chưa có tiếng Việt.
- Gọi từ `gearo-asr`, một chương trình Swift nằm cạnh lõi, chạy trong cùng sandbox không mạng như bản quét ([ADR 0008](0008-nhan-dang-chu.md)). Chương trình này không bật micro, chỉ đọc file.
- macOS không đặt dấu câu tiếng Việt, nên chữ được xuống dòng theo chỗ người nói ngừng và gom thành đoạn khoảng nửa phút. Trích dẫn ghi phút giây của đoạn.
- Bản ghi vào kho tài liệu như mọi file khác: tìm được, hỏi đáp được, xem lại toàn bộ chữ được.
- Biên bản đọc cả bản ghi thay vì chỉ các đoạn tìm thấy. Bản ghi dài trên 2.500 token được chia phần 1.800 token, ghi chú từng phần rồi mới viết. Ghi chú bị cắt thì chia đôi phần đó và làm lại.
- Máy chưa có tiếng Việt thì app chỉ cách thêm trong Cài đặt hệ thống. App không tự tải.

## Số đo trên Apple M1, macOS 27.0, giọng đọc máy từ dữ liệu test

| Phép đo | Kết quả |
|---|---|
| Tốc độ | 38 phút ghi âm trong 50 giây |
| Biên bản cuộc họp 1 phút, Gemma 4 E4B | 25 giây; đủ quyết định, 3/3 việc đúng người và hạn, trừ tên "Mai" nghe thành "May" |
| Biên bản cuộc họp 38 phút | 157 giây; 11/12 quyết định, 12/12 việc đúng hạn, 11/12 có người phụ trách |
| Đọc một mạch theo hai phần lớn (bản đầu, đã bỏ) | chỉ 5/12 quyết định |

Lỗi hay gặp: tên riêng ("Mai" thành "May"), từ gần âm ("tầng" thành "tầm", "cổng quét" thành "cổng Web"). Có lúc biên bản ghi việc mà thiếu chủ đề, ví dụ "gia hạn 6 tháng" không nói hợp đồng nào.

Chưa thử: cuộc họp thật nhiều người nói, giọng ba miền, phòng ồn, macOS 26. Chưa phân biệt được ai đang nói. Ghi âm trong app: xem [ADR 0010](0010-ghi-am-trong-app.md).
