# MYGEAR Gearo for Work

Ứng dụng trò chuyện AI chạy ngay trên máy tính, viết bằng Rust. Sau khi tải model một lần, ứng dụng dùng được khi không có Internet. Nội dung trò chuyện nằm lại trên máy, trừ khi bạn mở cho nhóm.

[English](README.en.md)

**Trạng thái: beta kỹ thuật, 0.2.0.** Mới thử trên macOS Apple Silicon (M1, macOS 27). Linux chưa thử, giao diện Windows chưa viết. Xem [ma trận nền tảng](docs/ma-tran.md).

## Có gì trong bản này

- Tải bộ chạy AI và model từ nguồn chính thức, có hỏi trước, kiểm tra SHA-256, tạm dừng và tải tiếp được.
- Trò chuyện với model GGUF: xem chữ hiện dần, dừng, trả lời lại, sửa tin đã gửi, lưu lịch sử.
- Chọn bộ chạy và model theo từng máy: hệ điều hành, x64 hay ARM64, loại GPU, bộ nhớ riêng hay dùng chung.
- Giao diện native: SwiftUI trên macOS, GPUI trên Linux.
- Khóa ngoại tuyến: từ chối mọi kết nối ra ngoài.
- Tiếng Việt và tiếng Anh, nền tối và sáng, cỡ chữ 100–200%.

### Trên macOS

- **Công cụ văn phòng:** viết email, trả lời khách, tờ trình, công văn, thông báo, báo cáo, kế hoạch, chương trình họp; dịch, soát lỗi, viết lại; tóm tắt, lập bảng, rút việc cần làm. Tự tạo được mẫu có chỗ trống để điền.
- **Việc cần làm:** thêm tay hoặc lấy từ biên bản và email, lưu ra Excel.
- **So sánh hai bản tài liệu:** máy so từng câu và đánh dấu chỗ khác; muốn thì nhờ AI giải thích.
- **Làm việc nhóm:** đồng nghiệp hỏi Gearo trên máy bạn bằng trình duyệt, qua Tailscale hoặc Cloudflare Tunnel. Mỗi người một mã, bạn chọn không gian nào được dùng. Mặc định tắt. Xem [cách mở cho nhóm](docs/lam-viec-nhom.md).

Trên macOS còn có không gian làm việc và hỏi đáp có trích dẫn trên PDF, bản quét, ảnh, ghi âm, Word, Excel, PowerPoint, và ghi âm cuộc họp rồi viết biên bản. Model GGUF đã tải bằng Ollama, LM Studio, Jan, GPT4All, llama.cpp hoặc Hugging Face được tìm thấy và dùng tại chỗ. Giao cho trợ lý một thư mục để đọc, sắp xếp file và tạo Word, Excel; mỗi thay đổi đều hỏi trước và hoàn tác được. Agent và tạo ảnh nằm ở các mốc sau, xem [lộ trình](ROADMAP.md).

## Tải bản dùng thử

Cho máy Mac Apple Silicon, macOS 15 trở lên: tải file DMG ở [trang phát hành](https://github.com/mygear-vn/gearo-for-work/releases), mở ra rồi kéo app vào Applications.

Bản này chưa được Apple công chứng, nên lần mở đầu tiên macOS sẽ chặn. Mở Cài đặt hệ thống, mục Quyền riêng tư & Bảo mật, kéo xuống và bấm Vẫn mở.

## Chạy từ mã nguồn

Cần Rust 1.95 trở lên. Trên macOS cần thêm Command Line Tools của Xcode có SDK macOS 26 trở lên.

macOS 15 trở lên, máy Apple Silicon. Đóng gói vào `dist` (ký tạm, chưa công chứng với Apple):

```bash
scripts/bundle-macos.sh
```

Linux:

```bash
cargo run --release -p gfw-desktop
```

Muốn thử mà không đụng dữ liệu thật, đặt `GEARO_WORK_DATA` thành một thư mục trống.

## Kiểm tra

```bash
cargo test --workspace --locked
```

```bash
scripts/test-macos.sh
```

Nghiệm thu với engine và model thật (tải khoảng 660 MB lần đầu):

```bash
cargo run --release -p gfw-service --example qc -- /tmp/gearo-qc setup
```

```bash
cargo run --release -p gfw-service --example qc -- /tmp/gearo-qc run
```

## Tài liệu

[PRD](docs/PRD.md) · [Kiến trúc](ARCHITECTURE.md) · [Giao thức của lõi](docs/giao-thuc-loi.md) · [Bố cục và chuyển động](docs/chuyen-dong.md) · [Làm việc nhóm](docs/lam-viec-nhom.md) · [Đóng góp](CONTRIBUTING.md) · [Bảo mật](SECURITY.md) · [Lộ trình](ROADMAP.md) · [Ma trận](docs/ma-tran.md) · [Báo cáo QC](docs/bao-cao-qc.md) · [Hướng dẫn thử tay](docs/thu-tay.md) · [Phát hành](docs/phat-hanh.md) · [Quyết định kỹ thuật](docs/adr/)

## Giấy phép

Mã của MYGEAR theo giấy phép MIT. Thành phần khác xem [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
