# ADR 0010: Ghi âm cuộc họp trong app

Trạng thái: chấp nhận, 30/12/2026. Chỉ macOS 26 trở lên.

## Quyết định

- Micro chỉ bật sau khi người dùng bấm Ghi âm cuộc họp, và tắt hẳn khi tạm dừng hoặc dừng. App không nghe trước, không tự ghi theo lịch.
- Trong lúc ghi, thanh đang ghi hiện ở mọi trang kèm giờ, tên micro và mức âm; biểu tượng ở Dock có dấu chấm; không đóng được cửa sổ. Thoát app thì phải xác nhận.
- App Swift ghi bằng `AVAudioEngine`, không qua lõi: quyền micro gắn với app mà người dùng thấy, và lõi không cần quyền này.
- Ghi AAC một kênh 24 kHz trong khung ADTS (`.aac`), khoảng 22 MB mỗi giờ. Mỗi khung tự đọc được, nên app tắt đột ngột vẫn còn phần đã ghi.
- File nằm trong `~/Music/Gearo for Work`: người dùng tự mở, sao lưu hoặc xóa được, và macOS không hỏi thêm quyền. Gỡ tài liệu khỏi Gearo không xóa file ghi âm.
- Bản ghi chưa đọc xong được nhớ lại và đọc tiếp ở lần mở sau. Nó vào không gian lúc bắt đầu ghi, dù người dùng đã chuyển sang không gian khác.
- Micro đổi hoặc bị rút: nối sang micro đang chọn. Không có, hoặc im hẳn 3 giây sau khi nối lại, thì tạm dừng và báo.
- Chỉ ghi micro, không ghi âm thanh của máy: người họp trực tuyến mà nghe qua tai nghe sẽ không có trong bản ghi. Ghi âm thanh của máy cần thêm một quyền riêng, để lại cho sau.

## So các định dạng khi app bị tắt đột ngột

File test 61,5 giây, chép file trên đĩa lúc chưa đóng:

| Định dạng | Đọc lại được |
|---|---|
| AAC trong ADTS | 61,5 giây |
| AAC trong CAF | 0 giây |
| M4A | không mở được |

## Khi phát hành

Bản ký tạm bị macOS hỏi lại quyền micro sau mỗi lần dựng. Bản ký chính thức có hardened runtime cần thêm quyền `com.apple.security.device.audio-input`.
