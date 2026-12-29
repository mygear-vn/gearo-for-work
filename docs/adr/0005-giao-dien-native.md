# ADR 0005: Mỗi hệ điều hành một giao diện native, chung một lõi Rust

Trạng thái: chấp nhận, 29/12/2026, theo yêu cầu của MYGEAR. Thay ADR 0003 trên macOS và Windows; Linux giữ GPUI.

- macOS dùng SwiftUI, Windows sẽ dùng WinUI 3, Linux dùng giao diện GPUI hiện có. Bố cục và chuyển động gần nhau theo [chuyen-dong.md](../chuyen-dong.md); thành phần, phông chữ, màu nhấn là của từng hệ.
- Giao diện native chạy lõi `gearo-core` làm tiến trình con và trao đổi JSON từng dòng qua stdin/stdout, xem [giao-thuc-loi.md](../giao-thuc-loi.md). Không mở cổng.
- Không dùng FFI: giữ được luật cấm mã `unsafe`, lõi sập không kéo giao diện sập theo, và C# dùng lại nguyên giao thức của Swift.
- Cái giá là thêm một tiến trình (khoảng 13 MB) và một lần mã hóa JSON cho mỗi đợt chữ.
- Câu chữ mô tả máy, engine, lỗi do lõi viết sẵn theo ngôn ngữ, để ba giao diện không nói khác nhau.
- App macOS cần macOS 15 trở lên. Build được chỉ với Command Line Tools; vì thế không dùng macro của SwiftUI như `@Entry`.
- `gfw-desktop` vẫn chạy được trên macOS để phát triển giao diện Linux, nhưng gói phát hành macOS là SwiftUI.
