# Gearo for Work

Màu chủ đạo là đỏ MYGEAR `#D62814`, viền nâu đen `#211E1B` và trắng kem `#FFF9EA`. Xanh ngọc nhạt `#92C9C5` dùng cho đường quét trên kính và tín hiệu hoạt động.

Mở [preview.html](preview.html) trong trình duyệt để xem sáu trạng thái trên nền sáng hoặc tối.
Bản SVG và PNG 1024 px dùng cho thiết kế. Bản ICNS chứa 6 biến thể 1× và 2×, từ 128 đến 512 pt; macOS tự thu các cỡ nhỏ hơn. Hình phải nằm trọn trong khung bo góc, nếu không macOS 26 trở lên bọc thêm một khung xám.

Trong SwiftUI, dùng `GearoIcon(pose: .thinking, size: 32)`. Các tệp PNG động có nền trong suốt, 160 × 160 px, 20 khung hình/giây. Hiển thị tối đa 80 pt trên Retina. Ba trạng thái `reading`, `thinking`, `speaking` lặp trong lúc xử lý. Các trạng thái `hello`, `success`, `attention` phát một lần. Khi bật Giảm chuyển động, app hiện khung đầu. Đặt nhãn văn bản cạnh icon để VoiceOver đọc được trạng thái.

## Xuất lại từ mã vector

Sửa hình và chuyển động trong render.cjs. Chạy từ thư mục gốc dự án trên macOS với Node 22.2 trở lên.

```sh
deps=$(mktemp -d)
npm install --prefix "$deps" @resvg/resvg-js@2.6.2
NODE_PATH="$deps/node_modules" node artwork/render.cjs
bash scripts/test-macos.sh
bash scripts/bundle-macos.sh
```

Bản dựng thông thường dùng tài nguyên đã xuất sẵn, không cần Node.
