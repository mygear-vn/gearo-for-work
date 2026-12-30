# ADR 0013: Làm việc nhóm qua Tailscale và Cloudflare Tunnel

Trạng thái: chấp nhận, 30/12/2026

## Quyết định

- Một máy chạy Gearo, đồng nghiệp dùng bằng trình duyệt. Họ không phải cài app hay model.
- Tắt mỗi lần mở app. Mở được chỉ khi người dùng bấm; khóa ngoại tuyến thì đóng ngay và không cho nối ra ngoài.
- Máy chủ chỉ nghe ở `127.0.0.1`. Tailscale hoặc cloudflared đã cài trên máy chuyển tiếp vào; Gearo không tự tải hai chương trình này và không mở cổng ra mạng LAN.
- Tailscale: chạy `tailscale serve` không có `--bg`, nên cấu hình tự mất khi dừng. Không dùng Funnel. Có chứng chỉ thì dùng HTTPS, không thì HTTP trong đường hầm đã mã hóa của Tailscale.
- Cloudflare: dùng địa chỉ tạm, không cần tài khoản. Chạy với thư mục cấu hình riêng để không đụng đường hầm có sẵn của người dùng.
- Trước khi đưa địa chỉ Cloudflare cho người dùng, Gearo gọi thử chính địa chỉ đó. cloudflared báo đã nối nhưng tên miền có thể chưa chạy.
- Mỗi thành viên một mã riêng, chỉ hiện một lần, máy lưu bản băm. Không có mật khẩu chung.
- Thành viên hỏi đáp trên tài liệu của không gian được chia sẻ, dùng công cụ văn phòng và danh sách việc chung. Không tới được thư mục giao cho trợ lý, cài đặt hay file gốc.
- Câu hỏi trả lời lần lượt, chủ máy trước. Mỗi người chỉ có một câu đang chờ, cả hàng tối đa 12 câu.
- Trang web hỏi lại mỗi 0,7 giây thay vì giữ kết nối, vì địa chỉ tạm của Cloudflare không hỗ trợ SSE.

## Giới hạn

- Máy chủ phải bật và Gearo phải mở.
- Địa chỉ Cloudflare đổi mỗi lần và không được cam kết hoạt động liên tục. Đường hầm gắn tên miền riêng chưa hỗ trợ.
- Chưa có giao diện để mở cho nhóm trên Linux.
- Thành viên chưa tự thêm được tài liệu.
