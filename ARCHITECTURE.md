# Kiến trúc

```
desktop (GPUI)                    service (Tokio)                      tiến trình riêng
┌───────────────────────┐ Command ┌──────────────────────────┐  Unix   ┌──────────────┐
│ features → design     │ ──64──► │ bus → Service            │ socket  │ llama-server │
│ shell    → vm         │ ◄──32── │  storage models security │ ◄─────► │ trong sandbox│
└───────────────────────┘  Event  │  inference               │  + khóa └──────────────┘
                                  └──────────────────────────┘
```

| Crate | Việc |
|---|---|
| `core` | Ngôn ngữ, lỗi có thông báo cho người dùng, đường dẫn, cài đặt |
| `security` | `NetGate` (cửa mạng duy nhất) và sandbox cho engine |
| `storage` | SQLite: hội thoại, model, cài đặt, nhật ký |
| `models` | Danh mục ghim SHA-256, tải tiếp, giải nén an toàn, đọc GGUF, đoán phần cứng |
| `inference` | Chạy `llama-server`, đọc luồng trả lời |
| `service` | Ghép các phần trên; `bus` là mặt duy nhất giao diện nhìn thấy |
| `desktop` | Giao diện. `design` bọc GPUI Kit, `features` là màn hình, `vm` là view-model không biết GPUI, `shell` là khung |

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
4. Mỗi giây lưu bản nháp. Dừng, lỗi hay tắt ứng dụng đều giữ phần đã viết và ghi rõ trạng thái.

## Dữ liệu

`~/Library/Application Support/vn.mygear.gearo-for-work` trên macOS, `$XDG_DATA_HOME/gearo-for-work` trên Linux; thư mục 0700, SQLite 0600.

| Bảng | Nội dung |
|---|---|
| `conversations` | Tiêu đề, thời điểm |
| `messages` | Vai trò, nội dung, trạng thái, model, số đo; tin bị thay thế khi sửa được đánh dấu |
| `models` | Tên, đường dẫn, SHA-256, giấy phép, nguồn tải hay tự thêm |
| `settings` | Cài đặt dạng JSON |
| `audit` | Tải, bật engine, đổi khóa ngoại tuyến. Không ghi nội dung trò chuyện |

Lược đồ có số phiên bản; dữ liệu của bản mới hơn bị từ chối thay vì ghi hỏng.
