# Làm việc nhóm

Đồng nghiệp hỏi Gearo trên máy bạn bằng trình duyệt. Model và tài liệu vẫn nằm ở máy bạn, họ không phải cài gì ngoài Tailscale (nếu chọn cách đó).

## Mở cho nhóm

1. Trong Gearo, mở **Nhóm**. Bật không gian mà nhóm được dùng.
2. Chọn cách kết nối:
   - **Tailscale (nên dùng):** chỉ người trong mạng Tailscale của bạn vào được. Máy bạn và máy họ đều phải cài và đăng nhập [Tailscale](https://tailscale.com/download).
   - **Cloudflare Tunnel:** ai có Internet cũng mở được địa chỉ, nhưng phải có mã mới vào. Cần cài `cloudflared` trên máy bạn. Nội dung đi qua máy chủ của Cloudflare và địa chỉ đổi mỗi lần mở.
3. Bấm **Mở cho nhóm**, đợi địa chỉ hiện ra.
4. Thêm từng người, rồi gửi riêng cho họ liên kết mời. Mã chỉ hiện một lần; mất thì bấm **Cấp mã mới**.

Cài `cloudflared` bằng Homebrew:

```bash
brew install cloudflared
```

Máy phải bật và Gearo phải mở. Thoát ứng dụng hoặc bật khóa ngoại tuyến là nhóm đóng lại.

## Ai thấy gì

- Thành viên hỏi được mọi tài liệu trong không gian đã bật và thấy chung danh sách việc cần làm. Đừng bật cho không gian có tài liệu riêng.
- Mỗi người chỉ thấy cuộc trò chuyện của mình. Các cuộc này lưu trên máy bạn.
- Thành viên không vào được không gian khác, cài đặt, file gốc hay thư mục bạn giao cho trợ lý.

## Khi không mở được

- *Tailscale đang tắt*: mở ứng dụng Tailscale rồi thử lại.
- *Địa chỉ Cloudflare chưa vào được*: Gearo gọi thử địa chỉ trước khi đưa cho bạn, và địa chỉ tạm đôi khi không chạy. Thử lại sau, cập nhật `cloudflared`, hoặc dùng Tailscale.

## English

Colleagues use Gearo on your Mac from a browser; the model and documents stay on your Mac.

1. Open **Team** and turn on the workspaces to share.
2. Choose **Tailscale** (only people in your Tailscale network; recommended) or **Cloudflare Tunnel** (a public address protected by codes; traffic passes through Cloudflare and the address changes every time).
3. Click **Open to the team** and wait for the address.
4. Add each person and send them their invite link privately. The code is shown once.

Members can ask about every document in a shared workspace and use its task list. They see only their own chats, which are stored on your Mac. They cannot reach other workspaces, settings, original files or a folder given to the assistant. Quitting Gearo or turning on the offline lock closes the team.
