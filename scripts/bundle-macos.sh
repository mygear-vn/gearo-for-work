#!/bin/bash
# Đóng gói app SwiftUI cùng lõi Rust cho macOS Apple Silicon.
# Mặc định ký tạm (ad hoc). Đặt GEARO_SIGN_IDENTITY="Developer ID Application: …" để ký thật.
# bundle-macos.sh [thư mục đích], mặc định là dist.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cargo build --release --locked -p gfw-host
swift build -c release --package-path apps/macos --scratch-path target/swift
app="${1:-dist}/Gearo for Work.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/licenses"
sed "s/@VERSION@/$version/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
cp target/swift/release/GearoForWork "$app/Contents/MacOS/gearo-for-work"
cp target/release/gearo-core target/swift/release/gearo-ocr target/swift/release/gearo-asr "$app/Contents/MacOS/"
strip -x "$app/Contents/MacOS/gearo-for-work" "$app/Contents/MacOS/gearo-ocr" "$app/Contents/MacOS/gearo-asr"
cp packaging/macos/Gearo.icns "$app/Contents/Resources/"
cp -R apps/macos/Sources/GearoForWork/Mascots "$app/Contents/Resources/"
cp LICENSE THIRD_PARTY_NOTICES.md "$app/Contents/Resources/licenses/"
# Hardened runtime bật cả ở bản ký tạm, để bản thử chạy giống bản ký thật.
identity="${GEARO_SIGN_IDENTITY:--}"
sign=(codesign --force --options runtime --sign "$identity")
[ "$identity" = - ] || sign+=(--timestamp)
for tool in gearo-core gearo-ocr gearo-asr; do "${sign[@]}" "$app/Contents/MacOS/$tool"; done
"${sign[@]}" --entitlements packaging/macos/Gearo.entitlements "$app"
codesign --verify --strict --deep "$app"
echo "$app"
