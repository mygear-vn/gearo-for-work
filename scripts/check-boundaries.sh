#!/bin/bash
# Giữ ranh giới kiến trúc: chỉ `desktop` (giao diện Linux) biết GPUI, và chỉ `design` chạm vào thành phần của GPUI Kit.
set -euo pipefail
cd "$(dirname "$0")/.."
bad=0
for manifest in crates/*/Cargo.toml; do
  crate=$(basename "$(dirname "$manifest")")
  [ "$crate" = desktop ] && continue
  if grep -nE '^\s*(gpui|zed-)' "$manifest"; then echo "LỖI: $crate phụ thuộc GPUI"; bad=1; fi
  tree=$(cargo tree --locked -p "gfw-$crate" -e normal,build --prefix none)
  if grep -E '^gpui' <<<"$tree"; then
    echo "LỖI: $crate kéo theo GPUI qua phụ thuộc gián tiếp"; bad=1
  fi
done
if grep -rnE 'gpui_kit::(component|base)|gpui_component' crates/desktop/src --include='*.rs' | grep -v '^crates/desktop/src/design/'; then
  echo "LỖI: dùng thẳng thành phần GPUI Kit ngoài design/"; bad=1
fi
if grep -rnE 'gpui|crate::(design|shell|features)' crates/desktop/src/vm | grep -v '^[^:]*:[0-9]*://!'; then
  echo "LỖI: view-model phụ thuộc giao diện"; bad=1
fi
if grep -rnE 'rusqlite|gfw_(storage|inference|models)|std::fs|block_on' crates/desktop/src --include='*.rs'; then
  echo "LỖI: giao diện tự làm I/O"; bad=1
fi
grep -qE '^gpui-kit = "=' Cargo.toml && grep -qE '^gpui_platform = "=' Cargo.toml || { echo "LỖI: GPUI chưa khóa đúng phiên bản"; bad=1; }
[ $bad = 0 ] && echo "Ranh giới kiến trúc: đạt"
exit $bad
