#!/bin/bash
# Đóng gói bản beta cho macOS Apple Silicon. Ký tạm (ad hoc), chưa công chứng với Apple.
#   scripts/bundle-macos.sh [tùy chọn thêm cho cargo build]
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cargo build --release --locked -p gfw-desktop "$@"
app="dist/Gearo for Work.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/licenses"
sed "s/@VERSION@/$version/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
cp target/release/gearo-for-work "$app/Contents/MacOS/"
cp LICENSE crates/desktop/assets/fonts/OFL.txt crates/desktop/assets/icons/LICENSE-LUCIDE "$app/Contents/Resources/licenses/"
[ -f THIRD_PARTY_NOTICES.md ] && cp THIRD_PARTY_NOTICES.md "$app/Contents/Resources/licenses/"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
echo "$app"
