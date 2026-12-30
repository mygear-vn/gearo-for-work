# Bảo mật

## Báo lỗ hổng

Đừng mở issue công khai. Gửi riêng cho nhóm qua [biểu mẫu báo lỗ hổng của GitHub](https://github.com/mygear-vn/gearo-for-work/security/advisories/new); chỉ bạn và người bảo trì đọc được.

Nên có:

- Phiên bản hoặc mã commit, hệ điều hành và loại máy.
- Các bước tái hiện, và kẻ tấn công làm được gì.
- File mẫu nếu cần. Dùng dữ liệu tự tạo, đừng gửi tài liệu, ghi âm hay nội dung trò chuyện thật.

Dự án đang ở bản beta nên chỉ sửa trên nhánh `main`. Xin đừng công bố trước khi có bản sửa; nhóm sẽ thống nhất thời điểm với bạn và ghi tên bạn nếu bạn muốn.

Lỗ hổng nằm trong llama.cpp, model hay thư viện khác thì báo cho dự án đó. Nếu cách Gearo dùng chúng làm lỗi nặng hơn thì báo cho cả nhóm.

**English:** please do not open a public issue. Report privately through the [GitHub vulnerability form](https://github.com/mygear-vn/gearo-for-work/security/advisories/new) with the commit, OS, steps to reproduce and impact. Use made-up data only. Only `main` receives fixes during the beta.

## Mô hình đe dọa

| Mối nguy | Biện pháp | Đã kiểm tra |
|---|---|---|
| Nội dung trò chuyện bị gửi ra ngoài | Không telemetry. Chỉ `NetGate` tạo được kết nối; giao diện dùng HTTP client rỗng của GPUI | `lsof`: hai tiến trình không có socket IP khi trò chuyện |
| Engine bị chiếm qua model độc | Tiến trình riêng, sandbox macOS cấm mạng IP, cấm đọc `/Users` và `/Volumes` ngoài phần được cấp, cấm chạy chương trình khác | Test tự động |
| Tài liệu độc làm hỏng bộ đọc | Đọc trong tiến trình con, giới hạn thời gian và dung lượng; trên macOS sandbox chỉ cho đọc đúng file đó. Bộ nhận dạng chữ chạy riêng, thêm quyền ghi vào bộ đệm của nó | Test tự động với file hỏng; sandbox dùng chung test với engine |
| Chương trình khác trên máy gọi engine | Unix socket trong thư mục 0700, khóa mới mỗi lần chạy, không nằm trong tham số dòng lệnh | Có |
| Tài liệu gài lệnh cho trợ lý sửa file | Trợ lý chỉ có năm công cụ, không xóa, không ghi đè, không chạy lệnh, không vào mạng; lõi kiểm tra đường dẫn; mỗi thay đổi đều chờ người dùng cho phép | Test tự động; thử với model thật và ghi chú có gài lệnh |
| File tải bị tráo | HTTPS, danh sách host, SHA-256 ghim trong mã; sai thì xóa | Test tự động |
| Gói nén độc, GGUF hỏng | Từ chối đường dẫn thoát ra ngoài và liên kết lạ; đọc GGUF có giới hạn | Test tự động |
| Chuyển hướng tới mạng nội bộ | Kiểm tra lại mỗi bước chuyển hướng, chỉ nhận IP công cộng | Test tự động |
| Markdown của model rò dữ liệu qua ảnh hoặc liên kết | Không tải ảnh; liên kết hiện đủ địa chỉ và hỏi trước; chỉ `http`, `https`, `mailto` | Test cho bộ lọc |
| Ứng dụng chết để lại engine giữ RAM | Tiến trình canh tắt engine ngay khi lõi mất; lần mở sau dọn lại nếu cần. Chỉ tắt tiến trình có đúng thư mục tạm của lần chạy đó | `kill -9` lõi khi đang trả lời: engine tắt trong 1 giây |
| Giao diện native và lõi bị nghe lén | Ống stdin/stdout riêng giữa cha và con, không cổng, không file | Test tự động |
| Người lạ vào được máy chủ của nhóm | Tắt mỗi lần mở app, chỉ mở khi người dùng bấm. Chỉ nghe ở `127.0.0.1`; Tailscale hoặc cloudflared chuyển tiếp vào. Mỗi thành viên một mã ngẫu nhiên 24 ký tự (120 bit), máy chỉ lưu bản băm; nhập sai nhiều lần thì phải đợi | Test tự động; thử thật qua Tailscale |
| Thành viên xem phần không được chia sẻ | Mỗi yêu cầu đều kiểm tra lại mã, không gian được chia sẻ và chủ của cuộc trò chuyện. Không có đường tới thư mục giao cho trợ lý, cài đặt hay file gốc; không gửi đường dẫn trên máy | Test tự động |
| Trang web khác lợi dụng phiên của thành viên | Kiểm tra `Host` và `Origin`, chỉ nhận JSON, cookie `HttpOnly` và `SameSite=Strict`, CSP không cho mã ngoài; trang không dựng HTML từ chữ của model | Test tự động |
| Đường nối còn mở sau khi app tắt hay sập | `tailscale serve` và `cloudflared` là tiến trình con ở chế độ tạm, được tiến trình canh tắt theo. Không dùng Funnel, không sửa cấu hình có sẵn | `kill -9` lõi: hai tiến trình tắt trong 4 giây, `tailscale serve status` trống như trước |
| Engine trên Windows nghe cổng loopback | Chỉ `127.0.0.1`, cổng ngẫu nhiên, bắt buộc có khóa | Kênh này đã thử trên macOS; Windows CHƯA KIỂM THỬ |

## Giới hạn đã biết

- Lõi không tự hỏi trước khi tải hay xóa; hộp thoại xác nhận nằm ở giao diện.
- Bản CUDA kèm thư viện NVIDIA theo giấy phép CUDA EULA, người dùng tải thẳng từ GitHub của llama.cpp. Hộp thoại tải có ghi giấy phép này.
- Mở cho nhóm qua Cloudflare thì nội dung đi qua máy chủ của Cloudflare và ai có địa chỉ cũng thấy trang nhập mã. Tailscale mã hóa giữa hai máy; khi mạng Tailscale không có chứng chỉ, địa chỉ là `http://` nhưng đường truyền vẫn được mã hóa.
- Ai có liên kết mời thì vào được bằng tên người đó. Lộ thì cấp mã mới, mã cũ mất tác dụng ngay.
- Cuộc trò chuyện của thành viên lưu trên máy chủ nhóm; người dùng chung tài khoản máy đó đọc được.
- SQLite không mã hóa. Ai mở được tài khoản máy tính thì đọc được lịch sử và chữ của tài liệu đã thêm; nên bật FileVault.
- Linux: engine không mở cổng IP, nhưng hệ điều hành chưa chặn mạng. Ứng dụng hiện rõ điều này.
- Chưa bắt gói tin khi rút mạng, mới kiểm tra bằng `lsof` và sandbox.
- Bản macOS chỉ ký tạm, chưa công chứng.
- Model tự thêm không có nguồn xác minh; ứng dụng ghi SHA-256 và nhắc người dùng.
