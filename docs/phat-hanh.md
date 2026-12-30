# Phát hành bản macOS

Tăng `version` trong `Cargo.toml`, chạy `python3 scripts/licenses.py`, commit, rồi đóng gói:

```bash
scripts/release-macos.sh
```

File DMG và mã SHA-256 nằm trong `dist/release`. Mặc định app chỉ được ký tạm, nên macOS chặn lần mở đầu tiên.

## Ký và công chứng

Cần tài khoản [Apple Developer Program](https://developer.apple.com/programs/enroll/) (99 USD mỗi năm). Đăng ký theo công ty cần mã D-U-N-S.

1. Chủ tài khoản tạo chứng chỉ **Developer ID Application** và cài vào Keychain của máy đóng gói. Xem tên chứng chỉ bằng `security find-identity -v -p codesigning`.
2. Lưu thông tin gửi công chứng vào Keychain. Lệnh hỏi Apple ID, mã nhóm và mật khẩu dành riêng cho ứng dụng:

```bash
xcrun notarytool store-credentials gearo-notary
```

3. Đóng gói kèm tên chứng chỉ:

```bash
GEARO_SIGN_IDENTITY="Developer ID Application: TÊN (MÃ NHÓM)" scripts/release-macos.sh
```

Kịch bản ký app, gửi Apple công chứng, gắn kết quả vào DMG và dừng nếu Apple từ chối. Không đưa chứng chỉ hay mật khẩu vào repo.

Đường ký thật **CHƯA KIỂM THỬ**, vì chưa có chứng chỉ. Bản ký tạm đã bật hardened runtime giống bản ký thật.
