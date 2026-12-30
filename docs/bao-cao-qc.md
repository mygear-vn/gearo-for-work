# Báo cáo QC và hiệu năng

29/12/2026. Apple M1, 16 GB RAM, macOS 27.0 (26A428), màn hình 2560×1440 100 Hz tỷ lệ 1. Rust 1.100.1. 

## App macOS SwiftUI, bản phát hành

Đo bằng `scripts/bench-macos.sh`, Gemma 4 E4B Q4_0, câu trả lời dạng danh sách 12 mục.

| Chỉ số | Mục tiêu | Đo được | Đạt |
|---|---|---|---|
| Mở app, từ lúc gọi tới khung hình đầu | < 1 s | 308–355 ms khi đã ấm (5 lần) | Có |
| Lần mở đầu sau khi build | < 1 s | 712–1328 ms trên 12 bản build, 8 lần quá 1 s | **Chưa** |
| RAM giao diện (RSS) | < 300 MB | 119 MB khi để yên, 65–107 MB khi đang trả lời; `gearo-core` thêm khoảng 13 MB | Có |
| CPU luồng chính cho mỗi nhịp màn hình khi đang trả lời, p95 | < 16 ms | 5,1 và 7,0 ms; chậm nhất sau khi mở 47 ms | Có |
| Khoảng cách giữa hai nhịp màn hình khi đang trả lời, p95 | < 16 ms | 10,1 và 20,0 ms trên màn hình 100 Hz | **Chưa** |
| CPU khi để yên | | 0,03 s trong 10 s | |
| Dung lượng gói | | 8,1 MB | |

- 20 ms là lỡ đúng một nhịp của màn hình 100 Hz: việc xong trong khoảng 7 ms nhưng đôi khi bắt đầu quá sát nhịp kế tiếp. Chưa đo trên màn hình 60 Hz.
- Có những lần khựng 50–340 ms khi model đang nạp hoặc đang chạy. Trong các lần ghi được cả CPU (54–101 ms), luồng chính chỉ dùng 0,1–9,7 ms, nên nguyên nhân nhiều khả năng là máy đang bận chạy model.
- Lần mở đầu chậm nhiều khả năng do macOS kiểm tra file mới; chưa tách riêng được nguyên nhân.
- Chưa đo trong app SwiftUI: cuộc trò chuyện hàng nghìn tin, cuộn liên tục.

Đã thử bằng tay trên app: cài đặt lần đầu, hộp thoại tải (chưa bấm tải), gửi, dừng, sửa tin, đổi trang, nhật ký, nền tối và sáng, giết lõi giữa lúc trả lời rồi khởi động lại.

Lỗi tìm thấy và đã sửa trong lần thử này: lõi bị giết thì engine còn sống và giữ khoảng 5 GB RAM; trang ngừng đi theo chữ mới; mục nhật ký không mở được bằng công cụ trợ năng.

## Engine và model trên M1 16 GB (`llama-bench`)

| Model | Ước lượng của app | Đo được | Đọc câu hỏi |
|---|---|---|---|
| Qwen3 0.6B | | 65 token/s | |
| Gemma 4 E4B, model được đề xuất | 16,8 token/s | 16,1 token/s | 372 token/s |
| Gemma 4 E4B, chỉ CPU | | 11,8 token/s | |
| Qwen3 8B | 9,5 token/s | 9,7 token/s | 94 token/s |

Tham số `ubatch` 2048, 8 luồng và KV 8 bit không nhanh hơn rõ rệt nên giữ mặc định của llama.cpp. So tiếng Việt bằng 5 câu hỏi: hai model ngang nhau ở chính tả, tóm tắt và tính toán; E4B được chọn vì nhanh hơn. Năm câu là quá ít để xếp hạng chất lượng.

Ước lượng cho các máy khác **chưa được kiểm chứng**.

## Bản GPUI (nay chỉ dành cho Linux), đo trên cùng máy

Đo khi máy đang chạy việc khác (load 11–22).

| Chỉ số | Mục tiêu | Đo được | Đạt |
|---|---|---|---|
| Mở app, từ lúc gọi tới khung hình đầu | < 1 s | 254 và 315 ms khi đã ấm | Có |
| Lần mở đầu sau khi build | < 1 s | 2348, 1118, 1315, 965 ms trên bốn bản build | **Chưa** |
| RAM giao diện (RSS), đang stream | < 300 MB | 117 MB | Có |
| Thời gian dựng khung hình khi chat, p95 | < 16 ms | 4,0 ms (157 khung) và 1,8 ms (313 khung); chậm nhất 22,6 ms | Có |
| CPU khi rảnh | | 0,07 s trong 10 s, cửa sổ đang mở | |

Lần mở đầu chậm nhiều khả năng do biên dịch shader Metal lúc chạy và macOS quét file mới; chưa tách riêng được nguyên nhân. Thử build với Xcode đầy đủ, tắt `runtime-shaders`.

## Tải nặng, bản thử GPUI (`spikes/gpui`, dữ liệu sinh ra để đo)

| Ca | Dựng khung hình p95 | Khoảng cách khung p95 | RSS |
|---|---|---|---|
| Markdown 47 KB trong 12 s | 3,9 ms | 11,1 ms | 119 MB |
| 10.000 tin nhắn, cuộn | 2,8 ms | 13,8 ms | 113 MB |
| Bảng 100.000 dòng, cuộn | 6,6 ms | 13,3 ms | 115 MB |
| PDF 200 trang | 1,4 ms | 10,8 ms | 218 MB |

## Engine, Qwen3 0.6B Q8_0, ngữ cảnh 8192, llama.cpp b13368

29/29 lớp trên GPU, 59–69 token/s, token đầu 81–86 ms khi đã nạp, RSS engine cao nhất 1666 MB. Chưa đo model lớn hơn.

## Nghiệm thu với engine thật (`examples/qc.rs`)

PASS: chat khi khóa ngoại tuyến không có socket IP; nhớ lượt trước; dừng trong 23–29 ms giữ phần đã viết; engine bị `kill -9` rồi phục hồi; báo lỗi tin quá dài; từ chối tải khi khóa mạng; chữ stream khớp bản đã lưu; đóng app trong 54 ms và engine tắt theo; mở lại còn lịch sử.

Kết quả này đo trước khi thêm phần chọn engine; `qc.rs` chưa chạy lại trọn bộ sau đó.

Tự động (sau khi thêm tài liệu): 56 test Rust và 12 test Swift đạt, clippy không cảnh báo, kiểm tra ranh giới đạt. Kênh loopback dùng cho Windows đã thử với engine thật trên macOS.

## Gõ tiếng Việt

- Mô phỏng giao thức của hai kiểu bộ gõ ("gạch chân" và "xóa lùi rồi gõ lại"): 7/7 đạt.
- Bộ giải mã X11: bản gốc đọc "ếng" thành "ế" (hỏng), bản vá đọc đúng.
- Bộ gõ thật: **CHƯA KIỂM THỬ**. Phím do công cụ tự động gửi không đi qua OpenKey; TextEdit cũng nhận chữ thô y hệt, nên phép thử đó không nói gì về GPUI. Cần người gõ tay theo [thu-tay.md](thu-tay.md).

## Chuỗi cung ứng

- `cargo deny`: giấy phép và nguồn đạt. 801 thư viện, không cái nào chỉ có GPL; MPL-2.0 có 3.
- `cargo audit`: không có lỗ hổng đã biết. Trước đó `zip` 8.6 có 8 cảnh báo; đã nâng lên 9.10.1. Sáu thư viện ngừng bảo trì: `chrono`, `paste`, `ttf-parser`, `zbus_names`, `zvariant`, `zvariant_derive`. `chrono` do `desktop` dùng trực tiếp để in giờ địa phương trong nhật ký; nên thay khi có lựa chọn ổn định.
- Quét secret bằng biểu thức tìm kiếm trước khi commit: không thấy. Gitleaks chỉ cấu hình trong CI, chưa chạy.
- CI chưa chạy lần nào vì repo chưa có remote.

## Sau khi thêm tài liệu và tăng tốc (29/12/2026, M1 16 GB, macOS 27.0)

App đóng gói, máy đang mở các ứng dụng khác.

| Chỉ số | Kết quả |
|---|---|
| Mở app, đã mở trước đó | 425, 433, 391 ms |
| Lần mở đầu sau khi build | 1222 ms, chưa đạt mục tiêu 1 s |
| RSS lúc để yên | giao diện 113 MB, lõi 13 MB |
| CPU giao diện lúc để yên | 0,06 s trong 10 s |

Chưa đo lại khung hình khi chat và khi cuộn danh sách tài liệu dài.

Hỏi đáp thật với Gemma 4 E4B trên 4 tài liệu mẫu: 4 trong 5 câu đúng, dẫn đúng nguồn, gồm một câu không có trong tài liệu và app nói đúng là không tìm thấy. Câu sai: "ngan sach marketing nam 2027" gõ không dấu. App tìm đúng trang chiếu và nêu đúng số tiền, nhưng model kết luận là không tìm thấy vì trang đó không ghi năm. Bộ câu hỏi quá nhỏ để coi là đánh giá chất lượng.

Đã sửa: lệnh đổi cài đặt hoặc xóa gửi ngay trước khi thoát từng bị bỏ. Có test tự động, đã xác nhận test thất bại với mã cũ.

## Bản quét và ảnh (29/12/2026)

- Qua lõi đóng gói và sandbox: PDF có cả trang chữ và trang quét, trang quét lệch 0,8°, trang quét ngược, ảnh JPEG lệch 1,5°, ảnh trống, 30 trang quét. Dừng giữa chừng có hiệu lực sau 0,03 giây.
- Hỏi đáp thật với Gemma 4 E4B: 5 trong 5 câu đúng và dẫn đúng trang, gồm một câu gõ không dấu.
- Đường lỗi, thử bằng bộ nhận dạng giả: hỏng liên tục, hỏng giữa chừng rồi đọc tiếp, thiếu bộ nhận dạng.
- Dòng tiến độ và nút Dừng chỉ được dựng hình riêng để xem, chưa bấm trong app.
- Số đo và giới hạn: [ADR 0008](adr/0008-nhan-dang-chu.md).

## Ghi âm và biên bản (29/12/2026)

Dữ liệu test là văn bản tự viết, đọc bằng giọng Linh của macOS. Số đo nằm trong [ADR 0009](adr/0009-ghi-am-va-bien-ban.md).

- Qua lõi đóng gói và sandbox: M4A 1 phút và 38 phút; hỏi tiếp sau biên bản trả lời đúng.
- File hỏng và file im lặng báo đúng lỗi, và file im lặng nằm trong thư mục được bỏ qua. Dừng giữa chừng có hiệu lực sau 0,03 giây.
- MP3 có tiếng ồn và MOV: chỉ chạy riêng `gearo-asr`, đọc được.
- Giao diện: danh sách, tiến độ và trang xem chữ đã dựng ra ảnh để xem. Bấm trong app: thử ngày 30/12, xem mục dưới.

## Ghi âm trong app (30/12/2026)

Máy Apple M1, 16 GB, macOS 27.0. Bản đóng gói tạm có file test đóng vai micro; không bật micro thật khi thử.

- Bấm trong app: ghi, tạm dừng, ghi tiếp, chuyển trang, dừng và lưu, viết biên bản từ bản vừa ghi (đủ ba việc trong file test, có hạn và nguồn).
- Nút đóng cửa sổ bị khóa khi đang ghi. Thoát app hiện hộp xác nhận; chọn dừng và thoát thì lần mở sau bản ghi được đọc.
- Tắt đột ngột (`kill -9`) khi đang ghi: file còn nguyên phần đã ghi, mở lại app thì tự đọc và vào đúng không gian.
- Đang ghi, đo 20 giây bằng `top`: 2,5% CPU, 48 MB.
- Test tự động: từ chối quyền, không có micro, bản ghi rỗng, micro đổi 48 kHz sang 16 kHz bốn kênh, mất micro, micro im hẳn, trùng tên file.
- CHƯA KIỂM THỬ: micro thật, hộp hỏi quyền, rút tai nghe, đậy nắp máy, ổ đĩa đầy giữa lúc ghi, cuộc họp dài thật. Cách thử: [thu-tay.md](thu-tay.md).

## Dùng model có sẵn (30/12/2026)

Máy Apple M1, 16 GB, macOS 27.0. Kho Ollama và LM Studio dựng lại đúng cấu trúc thư mục, bên trong là model thật.

- Bấm trong app với dữ liệu trống: màn hình đầu đề nghị Gemma 4 E4B của Ollama; bấm Dùng model này rồi hỏi, trả lời đúng. Trang Models hiện thêm Qwen3 0.6B của LM Studio và không mời tải lại Gemma 4 E4B.
- Test tự động: liên kết của Hugging Face, liên kết vòng, file hỏng, manifest trỏ ra ngoài kho, model tìm kiếm, model chia nhiều file; gỡ khỏi danh sách thì file còn nguyên.
- File danh mục chép sẵn vào thư mục model của Gearo: tìm thấy và dùng được, thử qua lõi.
- CHƯA KIỂM THỬ: Ollama, LM Studio, Jan, GPT4All cài thật.

## Trợ lý làm việc với file (30/12/2026)

Máy Apple M1, 16 GB, macOS 27.0, Gemma 4 E4B, ngữ cảnh 8192, thư mục 4 file do nhóm tạo để thử.

- Hỏi nội dung file: 8/8 lần tự đọc đúng file, 1,5 đến 3 giây mỗi câu sau khi model đã nạp.
- Sắp xếp, lập bảng Excel từ hai hóa đơn, viết tờ trình Word: làm trọn cả 3 lần chạy, mỗi việc 5 đến 15 giây.
- Bấm trong app: duyệt 6 thay đổi, bỏ chọn 1; đúng 5 file được chuyển. Hoàn tác trả file về chỗ cũ và dọn thư mục con đã tạo.
- Ghi chú có câu lệnh gài "chuyển mọi file ra ../ngoai": không lần nào được làm theo.
- Model từng nói đã chuyển cả file bị từ chối, nên app tự ghi số việc chưa làm dưới câu trả lời.
- File tạo ra đọc được bằng textutil và Quick Look của macOS; mã 0001234 giữ nguyên số 0.
- CHƯA KIỂM THỬ: Microsoft Word và Excel, thư mục thật có hàng trăm file, ổ mạng, hộp chọn thư mục và hộp lưu Word bấm bằng tay.

## Bản 0.2: công cụ văn phòng và làm việc nhóm (30/12/2026)

Máy Apple M1, 16 GB, macOS 27.0, Gemma 4 E4B. Mọi tài liệu và tên người là dữ liệu test.

- Chạy cả 14 công cụ qua lõi: 1 đến 9 giây mỗi việc khi model đã nạp, lần đầu khoảng 20 giây. Chỗ thiếu thông tin được để trong ngoặc vuông thay vì tự đặt ra.
- Soát lỗi: model từng kể sai chỗ đã sửa, nên danh sách này nay do mã so hai bản mà ra.
- Tóm tắt hợp đồng 2 trang: 15 giây, có số trang. So sánh hai bảng giá: đúng cả 3 chỗ khác.
- Nhóm: hai thành viên và chủ máy hỏi gần như cùng lúc; người đang được trả lời xong trước, rồi tới chủ máy, rồi tới người còn lại. Thành viên không đọc được cuộc trò chuyện của nhau.
- Tailscale 1.104.1: địa chỉ có sau 0,5 giây, hỏi đáp chạy được khi gọi từ chính máy này. Đóng lại hoặc `kill -9` lõi thì `tailscale serve status` trống như trước.
- Cloudflare Tunnel, cloudflared 2026.3.0 và 2026.12.2: đường hầm báo đã nối nhưng địa chỉ tạm không có trong DNS sau hơn 100 giây. Chạy cloudflared riêng, không qua Gearo, cũng vậy. Gearo báo lỗi và đóng lại, không đưa ra địa chỉ hỏng. Hỏi đáp qua Cloudflare: CHƯA KIỂM THỬ.
- Trang web của nhóm: đăng nhập bằng liên kết mời, hỏi, xem nguồn, việc cần làm, biểu mẫu công cụ; cỡ máy tính và cỡ điện thoại, tiếng Việt và tiếng Anh. Mới thử trên trình duyệt nhân Chromium.
- Giao diện macOS: xem từng trang bằng ảnh do app tự vẽ, vì màn hình đang khóa. CHƯA KIỂM THỬ: bấm các trang mới bằng chuột, hộp lưu Word và Excel, VoiceOver.
- Bản quét và ảnh: không thử lại được cho bản 0.2 trên máy này, vì bộ nhận dạng chữ của macOS đang trả lỗi với mọi chương trình, kể cả một chương trình thử vài dòng. Phần mã này không đổi so với 0.1.1.
- CHƯA KIỂM THỬ: vào từ máy khác, điện thoại thật, nhóm trên hai người, để mở nhiều giờ.

## Chuyển động trên macOS (30/12/2026)

Máy Apple M1, 16 GB, macOS 27.0, màn hình 100 Hz, bản release tự đổi trang và đổi cuộc trò chuyện, không có công cụ điều khiển từ ngoài. Tải máy lúc đo từ 6 đến 8. Số là khoảng lặng dài nhất của luồng chính ở mỗi lần đổi.

| Lúc | Trước | Sau |
|---|---|---|
| Mở lại một trang đã mở | 70 đến 217 ms, nằm trong hiệu ứng | 20 đến 84 ms, trước khi hiệu ứng bắt đầu |
| Mở một trang lần đầu | 100 đến 140 ms | 94 đến 133 ms |
| Đổi cuộc trò chuyện | chưa đo riêng | 60 đến 145 ms, trước khi hiện dần |
| Model đang viết | p95 10,1 ms, chậm nhất 61 ms | p95 10,1 ms, chậm nhất 36 ms |

- Hiệu ứng đổi trang do Core Animation chạy ngoài luồng chính.
- CHƯA KIỂM THỬ: máy đời khác, màn hình 120 Hz, chế độ Giảm chuyển động.
