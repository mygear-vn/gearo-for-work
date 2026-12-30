# Kiến trúc

```
giao diện                      lõi Rust                               tiến trình riêng
┌────────────────┐ JSON qua ┌──────────────────────────┐  Unix   ┌──────────────┐
│ macOS: SwiftUI │ stdin/out│ host → bus → Service     │ socket  │ llama-server │
│ Windows: WinUI │ ◄──────► │  storage models security │ ◄─────► │ trong sandbox│
└────────────────┘          │  inference               │  + khóa └──────────────┘
┌────────────────┐ Command  │                          │
│ Linux: GPUI    │ ◄──────► │ bus (cùng tiến trình)    │
└────────────────┘ Event    └──────────────────────────┘
```

Trên macOS và Windows, lõi là chương trình `gearo-core` nằm trong gói ứng dụng ([giao thức](docs/giao-thuc-loi.md), [ADR 0005](docs/adr/0005-giao-dien-native.md)). WinUI chưa viết. Trên Windows, kênh tới engine là cổng loopback ngẫu nhiên có khóa thay cho Unix socket.

| Crate | Việc |
|---|---|
| `core` | Ngôn ngữ, lỗi có thông báo cho người dùng, đường dẫn, cài đặt |
| `security` | `NetGate` (cửa mạng duy nhất) và sandbox cho engine |
| `storage` | SQLite: không gian làm việc, hội thoại, tài liệu và chỉ mục tìm kiếm, model, cài đặt, nhật ký |
| `documents` | Đọc chữ từ PDF, Office, văn bản và cắt đoạn; chỉ chạy trong tiến trình con |
| `apps/macos/Sources/GearoOCR` | Chương trình Swift nhận dạng chữ trong bản quét và ảnh, xem [ADR 0008](docs/adr/0008-nhan-dang-chu.md) |
| `apps/macos/Sources/GearoASR` | Chương trình Swift chuyển ghi âm thành chữ, xem [ADR 0009](docs/adr/0009-ghi-am-va-bien-ban.md) |
| `models` | Danh mục ghim SHA-256, tải tiếp, giải nén an toàn, đọc GGUF, nhận diện phần cứng, chọn engine và model theo máy |
| `inference` | Chạy `llama-server`, đọc luồng trả lời |
| `service` | Ghép các phần trên; `bus` là mặt duy nhất giao diện nhìn thấy |
| `host` | `gearo-core`: đưa `bus` ra stdin/stdout cho giao diện native |
| `desktop` | Giao diện Linux. `design` bọc GPUI Kit, `features` là màn hình, `vm` là view-model không biết GPUI, `shell` là khung |

`apps/macos` là gói Swift: `GearoKit` (giao thức, trạng thái, Markdown, không có giao diện) và `GearoForWork` (màn hình SwiftUI).

## Chọn engine và model theo máy

Lõi đọc hệ điều hành, kiến trúc, GPU và kiểu bộ nhớ rồi xếp các bản llama.cpp chính thức:

| Máy | Thứ tự engine |
|---|---|
| macOS ARM64 | Metal |
| x64, NVIDIA | CUDA 13 hoặc 12 theo driver, Vulkan, CPU |
| x64, AMD hoặc Intel | Vulkan, CPU |
| Linux ARM64, NVIDIA (GB10) | CUDA 13, Vulkan, CPU |
| Windows ARM64, Adreno | OpenCL, Vulkan, CPU |

- Bộ nhớ dùng chung (Apple, GB10): ngân sách là RAM trừ phần chừa cho hệ thống. GPU rời: VRAM trước, phần tràn tính theo băng thông RAM.
- Tốc độ ước lượng từ băng thông bộ nhớ và số byte đọc cho mỗi token; model MoE chỉ tính phần thực đọc. Dưới 8 token/s thì ghi là chậm và không đề xuất.
- Engine GPU cài xong được hỏi danh sách thiết bị. Không thấy GPU thì bị gỡ, đánh dấu hỏng, và lần sau chọn bản kế tiếp.

## Luật ranh giới

`scripts/check-boundaries.sh` kiểm tra trong CI:

- Chỉ `desktop` phụ thuộc GPUI, kể cả gián tiếp.
- Chỉ `desktop/src/design` dùng thành phần của GPUI Kit.
- `vm` không biết GPUI. `desktop` không mở SQLite, file hay engine.
- GPUI và GPUI Kit khóa đúng phiên bản.

## Một lượt trả lời

1. Màn hình Chat gửi `Command::Send`. Luồng service ghi tin vào SQLite, tạo chỗ cho câu trả lời.
2. Engine bật nếu chưa chạy. Lịch sử được cắt cho vừa ngữ cảnh; số tin bị lược hiện ra cho người dùng.
3. Chữ về được gom mỗi 24 ms thành `Event::Text`. Chỉ khung Markdown đang viết được phân tích lại.
4. Trên giao diện native, đoạn và mục danh sách đã viết xong không dựng lại.
5. Mỗi giây lưu bản nháp. Dừng, lỗi hay tắt ứng dụng đều giữ phần đã viết và ghi rõ trạng thái.

## Làm việc nhóm

`service/src/team` là máy chủ HTTP nhỏ trong lõi, chỉ nghe ở `127.0.0.1` và chỉ chạy khi người dùng mở. `link.rs` nối nó ra ngoài bằng `tailscale serve` hoặc `cloudflared`. Trang web cho thành viên nằm sẵn trong lõi, không tải gì từ nơi khác. Câu hỏi của mọi người đi chung một hàng chờ (`queue.rs`), chủ máy được trả lời trước. Xem [ADR 0013](docs/adr/0013-lam-viec-nhom.md).

## Công cụ văn phòng

`service/src/tools.rs` khai báo từng công cụ: các ô cần điền và lời dẫn cho model. Giao diện dựng biểu mẫu từ khai báo này, nên thêm công cụ không phải sửa giao diện. So sánh văn bản, danh sách chỗ đã sửa khi soát lỗi và việc cần làm do mã tính, không hỏi model.

## Dữ liệu

`~/Library/Application Support/vn.mygear.gearo-for-work` trên macOS, `$XDG_DATA_HOME/gearo-for-work` trên Linux; thư mục 0700, SQLite 0600.

| Bảng | Nội dung |
|---|---|
| `conversations` | Tiêu đề, thời điểm |
| `messages` | Vai trò, nội dung, trạng thái, model, số đo; tin bị thay thế khi sửa được đánh dấu |
| `members` | Thành viên nhóm: tên, bản băm của mã, lần vào cuối |
| `tasks`, `templates` | Việc cần làm của từng không gian, mẫu yêu cầu tự viết |
| `models` | Tên, đường dẫn, SHA-256, giấy phép, nguồn tải hay tự thêm |
| `settings` | Cài đặt dạng JSON |
| `audit` | Tải, bật engine, đổi khóa ngoại tuyến, mở cho nhóm, thêm và xóa thành viên. Không ghi nội dung trò chuyện |

Lược đồ có số phiên bản; dữ liệu của bản mới hơn bị từ chối thay vì ghi hỏng.
