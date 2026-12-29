# ADR 0001: Repo mới, viết từ đầu bằng Rust

Trạng thái: chấp nhận, 28/12/2026

**Bối cảnh.** Sản phẩm phải độc lập về mã nguồn, giao diện, tên gọi và dữ liệu, chạy trên máy người dùng.

**Quyết định.** Cargo workspace mới, giấy phép MIT cho mã của MYGEAR. Không đọc hay dùng lại mã, binary, giao diện, biểu tượng, prompt của sản phẩm khác. Không lấy một framework agent hoàn chỉnh làm lõi. Mỗi crate chỉ được thêm khi có lát cắt chạy thật cần tới nó.

**Hệ quả.** Các crate agent, documents, retrieval, audio, media, workflows trong bản bàn giao chưa tồn tại. Chúng xuất hiện cùng mốc cần tới, không có khung rỗng.
