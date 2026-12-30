#!/bin/bash
# Đóng gói bản phát hành macOS thành file DMG và SHA-256 trong dist/release.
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
(cd dist/release && shasum -a 256 "$name" | tee "$name.sha256")
