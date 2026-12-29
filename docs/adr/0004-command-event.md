# ADR 0004: Command/Event có hàng đợi giới hạn

Trạng thái: chấp nhận, 29/12/2026

- Giao diện gửi `Command` (hàng đợi 64) và nhận `Event` (hàng đợi 32). SQLite và engine không bao giờ chạy trên luồng giao diện.
- Chữ gom mỗi 24 ms. Giao diện chậm thì chữ dồn ở service rồi đi thành một sự kiện lớn hơn: không mất chữ, không phình bộ nhớ.
- Dừng trả lời không qua hàng đợi.
- Tin không gửi được quay về ô nhập nguyên văn.
- Khi thoát, giao diện đợi service ghi nốt và tắt engine. Đo được 54 ms.
