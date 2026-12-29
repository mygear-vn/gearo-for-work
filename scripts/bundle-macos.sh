#!/bin/bash
# Đóng gói app SwiftUI cùng lõi Rust cho macOS Apple Silicon. Ký tạm (ad hoc), chưa công chứng.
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
cp LICENSE THIRD_PARTY_NOTICES.md "$app/Contents/Resources/licenses/"
codesign --force --sign - "$app/Contents/MacOS/gearo-core"
codesign --force --sign - "$app/Contents/MacOS/gearo-ocr"
codesign --force --sign - "$app/Contents/MacOS/gearo-asr"
codesign --force --sign - "$app"
codesign --verify --strict --deep "$app"
echo "$app"
