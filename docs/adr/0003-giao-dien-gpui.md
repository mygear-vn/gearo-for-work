# ADR 0003: Giao diện bằng GPUI và GPUI Kit

Trạng thái: **chấp nhận có điều kiện**, 29/12/2026. Điều kiện còn mở: gõ tiếng Việt bằng bộ gõ thật, và chạy thật trên Windows và Linux.. Từ ADR 0005 chỉ còn áp dụng cho Linux.

**Quyết định.** Dùng `gpui` 0.3.0 qua `gpui-kit` 1.2.0, khóa đúng phiên bản. Chỉ crate `desktop` biết GPUI; `scripts/check-boundaries.sh` kiểm tra trong CI. Lớp ứng dụng nói chuyện với giao diện qua `Command` và `Event`, nên nếu điều kiện còn mở không đạt thì chỉ phải thay crate `desktop`.

**Bằng chứng.** Bản thử trong `spikes/gpui`, số đo trong [bao-cao-qc.md](../bao-cao-qc.md): tất cả hạng mục tải đạt mục tiêu khung hình và RAM trên M1.

**Rủi ro.**

| Rủi ro | Cách xử lý |
|---|---|
| `gpui` chưa 1.0, `gpui-kit` 1.2.0 mới phát hành ngày 28/12/2026 | Khóa `=`; mỗi lần nâng chạy lại bộ thử giao diện |
| X11 với IBus mất chữ cuối khi gõ Telex ([zed#220](https://github.com/zed-industries/gpui/issues/220)) | Vá `zed-xim-ctext` 0.3.0 bằng mã của bản chính thức `xim-ctext` 0.5.1. Đây là vá một thư viện phụ thuộc, **không phải fork GPUI**. Đối chứng: bản chưa vá đọc "ếng" thành "ế". Chưa thử trên máy Linux thật |
| Windows: bộ gõ không hủy phần đang soạn khi mất tiêu điểm ([zed#218](https://github.com/zed-industries/gpui/issues/218)) | Chưa thử |
| GPUI Kit báo Enter cả khi đang soạn | Chỉ gửi khi `!is_composing()`, có test |
| Trình đọc màn hình còn thiếu ([zed#679](https://github.com/zed-industries/gpui/issues/679)) | Mỗi nút và tin nhắn có tên và vai trò; cần người dùng VoiceOver, NVDA, Orca thử |

**Phương án dự phòng.** Slint, rồi Iced. egui và Iced trong khảo sát ban đầu đã bị loại khỏi repo.
