# Giao thức của lõi (phiên bản 2)

`gearo-core` là lõi của các giao diện native. Giao diện mở nó làm tiến trình con, ghi lệnh vào stdin và đọc sự kiện ở stdout. Mỗi dòng là một đối tượng JSON, UTF-8, kết thúc bằng `\n`. stderr chỉ để chẩn đoán.

## Vòng đời

1. Dòng đầu tiên lõi gửi là `{"type":"hello","protocol":2,"version":"0.1.0"}`. `protocol` khác số mình biết thì giao diện phải báo lỗi và dừng.
2. Lõi gửi ngay `settings`, `status`, `library`.
3. Giao diện đóng stdin khi muốn thoát, rồi đợi lõi kết thúc. Lõi làm nốt các lệnh đổi và xóa đã nhận, ghi nốt câu trả lời dở và tắt engine; lệnh gửi tin, tải và thêm tài liệu còn xếp hàng thì bị bỏ. Giao diện sập cũng làm stdin đóng.
4. Lõi kết thúc khi stdin còn mở nghĩa là nó đã sập: giữ nguyên màn hình, cho người dùng khởi động lại. Engine được một tiến trình canh tắt theo.

Thư mục dữ liệu chỉ mở được bởi một lõi; lõi thứ hai trả `fatal`.

## Lệnh

`{"cmd":"tên","arg":…}`. Lệnh không có tham số thì bỏ `arg`. Dòng hỏng hoặc dài quá 16 MB bị bỏ qua hoặc kết thúc phiên, không bao giờ được chạy một phần.

| `cmd` | `arg` |
|---|---|
| `send` | `{"conversation": id hoặc null, "text": …}` |
| `editAndResend` | `{"conversation": id, "message": số, "text": …}` |
| `openConversation` | id, hoặc null cho màn hình mới |
| `regenerate`, `deleteConversation` | id cuộc trò chuyện |
| `stop` | không có; đi thẳng, không xếp hàng |
| `download`, `pauseDownload`, `discardDownload` | id của model hoặc engine |
| `importModel` | đường dẫn file GGUF |
| `useFound` | `path` của một mục trong `status.found`; kiểm tra file rồi chọn làm model đang dùng |
| `findModels` | không có; tìm lại model ứng dụng khác đã tải. Lõi tự tìm một lần khi mở |
| `selectModel`, `deleteModel`, `selectEngine`, `deleteEngine` | id |
| `unload`, `loadAudit` | không có |
| `exportAudit` | đường dẫn file CSV sẽ ghi |
| `addDocuments` | danh sách đường dẫn file hoặc thư mục |
| `stopReading` | không có; bỏ các file chưa đọc xong |
| `addRecording` | `{path, workspace}`: bản ghi âm của app, vào không gian lúc bắt đầu ghi; không gian đã xóa thì vào không gian đang mở |
| `writeMinutes` | id tài liệu ghi âm; mở cuộc trò chuyện mới và viết biên bản |
| `readDocument` | id tài liệu; trả về sự kiện `document` |
| `deleteDocument`, `selectWorkspace`, `deleteWorkspace` | id |
| `chooseFolder` | đường dẫn thư mục giao cho trợ lý trong không gian đang mở, hoặc null để thôi giao |
| `decide` | `{"message": số, "allow": [số thứ tự]}`: cho phép các việc này, từ chối các việc còn lại đang chờ |
| `undo` | số của tin; hoàn tác mọi thay đổi file của câu trả lời đó |
| `saveAnswer` | `{"conversation": id, "message": số, "path": …}`: ghi câu trả lời thành file Word, thay file đã có |
| `createWorkspace` | tên |
| `renameWorkspace` | `{"id": …, "name": …}` |
| `change` | `{"key": "lang"｜"theme"｜"uiScale"｜"offlineLock"｜"contextTokens"｜"thinking"｜"useDocuments", "value": …}` |

Giao diện phải hỏi người dùng trước khi gửi `download`, `deleteModel`, `deleteConversation`, `deleteDocument`, `deleteWorkspace`. Lõi không tự hỏi.

## Sự kiện

| `type` | Nội dung |
|---|---|
| `settings` | Mọi cài đặt; kèm `status` khi câu chữ đổi theo |
| `status` | Máy, bộ nhớ, engine, danh mục model, tiến độ tải. `found`: model ứng dụng khác đã tải (`path`, `name`, `app`, `size`, `fits`, `note`); `reading`: số file đang chờ; `readingPage`: `[đã xong, tổng số]` trang của bản quét đang nhận dạng, hoặc null; `readingTime`: `[đã nghe, độ dài]` tính theo giây của bản ghi âm; `writingPart`: `[phần, tổng số]` khi viết biên bản từ bản ghi dài |
| `document` | Chữ đã đọc được của tài liệu: `id`, `name`, `parts` gồm `place` và `text` |
| `library` | `workspaces` (kèm `folder` đã giao), `documents` và `conversations` của không gian đang mở, `models` đã có trên máy |
| `conversation` | `id` và toàn bộ `messages` của cuộc đang mở. `sources` của tin: null khi không hỏi tài liệu, rỗng khi không tìm thấy. `steps`: việc với file, gồm `number`, `kind` (`read`, `move`, `word`, `excel`, `note`), `state` (`running`, `waiting`, `done`, `refused`, `failed`, `undone`, `cancelled`), `path`, `to`, `content`, `partial`, `problem`, `file`. Có việc `waiting` thì lõi đang chờ `decide` |
| `text` | `message`, `append` (chữ nối thêm), `thinking`, `dropped` (số tin cũ bị lược) |
| `sendRejected` | `text` trả về ô nhập nguyên văn, kèm `error` |
| `failed` | `error`: việc vừa làm không thành |
| `fatal` | `error`: không mở được dữ liệu, phiên kết thúc |
| `audit` | `entries` |

`error` và mọi câu mô tả đã đúng ngôn ngữ người dùng chọn. Giao diện đọc chậm thì lõi dồn chữ thành sự kiện `text` lớn hơn, không mất chữ.

Khuôn dữ liệu chính xác: `crates/host/src/wire.rs` và `apps/macos/Sources/GearoKit/Wire.swift`. Thêm trường thì không cần đổi `protocol`; đổi hoặc bỏ trường thì phải tăng.
