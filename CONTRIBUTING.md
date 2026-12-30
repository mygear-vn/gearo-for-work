# Đóng góp cho Gearo for Work

[English below](#english)

Cảm ơn bạn đã quan tâm. Báo lỗi, sửa tài liệu và thử trên máy khác đều giúp ích, nhất là Linux và Windows, vì [ma trận nền tảng](docs/ma-tran.md) còn nhiều ô chưa kiểm thử.

Lỗ hổng bảo mật thì đừng mở issue, xem [SECURITY.md](SECURITY.md).

## Báo lỗi

Mở issue, ghi hệ điều hành, loại máy và RAM, model đang dùng, các bước làm lại, điều bạn mong đợi và điều đã xảy ra. Đừng đính kèm tài liệu, ghi âm hay nội dung trò chuyện thật.

## Trước khi viết mã

- Sửa nhỏ thì gửi thẳng pull request.
- Tính năng mới, thư viện mới hoặc thay đổi giao thức thì mở issue bàn trước. Xem [lộ trình](ROADMAP.md) và [kiến trúc](ARCHITECTURE.md).

## Dựng và kiểm tra

Cần Rust 1.95 trở lên. Trên macOS cần thêm Xcode hoặc Command Line Tools có SDK macOS 26 trở lên. Cách chạy ứng dụng nằm trong [README](README.md#chạy-từ-mã-nguồn).

Đặt `GEARO_WORK_DATA` thành một thư mục trống để không đụng dữ liệu thật của bạn. Trước khi gửi, chạy:

```bash
cargo fmt --check
```

```bash
cargo clippy --workspace --all-targets --locked -- -D warnings
```

```bash
cargo test --workspace --locked
```

```bash
scripts/check-boundaries.sh
```

Có sửa phần macOS thì chạy thêm:

```bash
scripts/test-macos.sh
```

Thêm hay nâng thư viện Rust thì cập nhật danh sách giấy phép bằng `python3 scripts/licenses.py`.

## Những điều không thay đổi

- Không telemetry, không tự gửi dữ liệu ra ngoài. Mọi kết nối đi qua `NetGate`.
- Engine và bộ đọc tài liệu chạy trong tiến trình riêng, có sandbox trên macOS.
- Trợ lý không được chạy lệnh tùy ý, và phải hỏi trước mỗi thay đổi file.
- Không có nút giả hay kết quả giả. Phần chưa thử thì ghi "CHƯA KIỂM THỬ".
- Engine và model tải về phải ghim SHA-256 và ghi rõ giấy phép.
- Dữ liệu test phải tự tạo và ghi rõ là dữ liệu test. Không đưa dữ liệu khách hàng, khóa hay mật khẩu vào repo.
- Chuỗi hiện cho người dùng có cả tiếng Việt và tiếng Anh.

## Gửi pull request

- Mỗi pull request làm một việc, có test cho phần sửa.
- Mô tả vì sao cần đổi và bạn đã thử trên máy nào. Đổi giao diện thì kèm ảnh.
- Quyết định kỹ thuật lớn thì thêm một file trong [docs/adr](docs/adr/).
- Chỉ gửi mã bạn có quyền gửi. Đóng góp được nhận theo [giấy phép MIT](LICENSE) của dự án.

## English

Bug reports, documentation fixes and test results from other machines are welcome, in Vietnamese or English.

- Report security problems privately, see [SECURITY.md](SECURITY.md).
- Open an issue before adding a feature or a dependency, or changing the protocol. Small fixes can go straight to a pull request.
- You need Rust 1.95 or later and, on macOS, the macOS 26 SDK or later. Run the commands above before sending a pull request.
- Set `GEARO_WORK_DATA` to an empty folder so that tests by hand do not touch your real data.
- No telemetry, no arbitrary shell access for the assistant, no fake buttons or results. Test data must be made up and labelled as such.
- User-facing text needs both Vietnamese and English.
- Contributions are accepted under the project's [MIT licence](LICENSE).
