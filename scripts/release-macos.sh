#!/bin/bash
# Đóng gói bản phát hành macOS thành file DMG và SHA-256 trong dist/release.
# Có GEARO_SIGN_IDENTITY thì ký thật, gửi Apple công chứng và gắn kết quả vào DMG. Mật khẩu nằm trong
# Keychain, lưu một lần bằng: xcrun notarytool store-credentials gearo-notary
# Lấy mã từ commit đang đứng, không lấy thay đổi chưa commit và không để lọt đường dẫn của máy dựng.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
version=$(git show HEAD:Cargo.toml | sed -n 's/^version = "\(.*\)"/\1/p' | head -1)
name="Gearo-for-Work-$version-macos-arm64.dmg"
work=$(cd "$(mktemp -d)" && pwd -P)
trap 'git -C "$root" worktree remove --force "$work/src" 2>/dev/null || true; rm -rf "$work"' EXIT
git worktree add -q --detach "$work/src" HEAD
export RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$work/src=/src --remap-path-prefix=$HOME=/home"
unset CARGO_TARGET_DIR
"$work/src/scripts/bundle-macos.sh" "$work/dmg"
app="$work/dmg/Gearo for Work.app"
if grep -rqaF "$HOME" "$app"; then echo "Bản đóng gói còn chứa $HOME" >&2; exit 1; fi
ln -s /Applications "$work/dmg/Applications"
mkdir -p dist/release
hdiutil create -quiet -ov -fs HFS+ -format UDZO -volname "Gearo for Work $version" -srcfolder "$work/dmg" "dist/release/$name"
if [ -n "${GEARO_SIGN_IDENTITY:-}" ]; then
  codesign --timestamp --sign "$GEARO_SIGN_IDENTITY" "dist/release/$name"
  xcrun notarytool submit "dist/release/$name" --keychain-profile "${GEARO_NOTARY_PROFILE:-gearo-notary}" --wait
  # Apple từ chối thì chưa có gì để gắn, và lệnh dưới dừng kịch bản.
  xcrun stapler staple "dist/release/$name"
  spctl --assess --type open --context context:primary-signature --verbose "dist/release/$name"
else
  echo "Bản ký tạm: macOS sẽ chặn lần mở đầu tiên." >&2
fi
(cd dist/release && shasum -a 256 "$name" | tee "$name.sha256")
