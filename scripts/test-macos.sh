#!/bin/bash
# Test phần Swift. Command Line Tools có sẵn Testing.framework nhưng SwiftPM không tự tìm thấy,
# nên phải chỉ đường; có Xcode thì không cần.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --locked -q -p gfw-host
export GEARO_CORE="${CARGO_TARGET_DIR:-$PWD/target}/debug/gearo-core"
flags=()
dev="$(xcode-select -p)/Library/Developer"
if [ -d "$dev/Frameworks/Testing.framework" ]; then
  flags=(-Xswiftc "-F$dev/Frameworks" -Xlinker "-F$dev/Frameworks"
    -Xlinker -rpath -Xlinker "$dev/Frameworks" -Xlinker -rpath -Xlinker "$dev/usr/lib")
fi
log=$(mktemp); trap 'rm -f "$log"' EXIT
swift test --package-path apps/macos --scratch-path target/swift ${flags[@]+"${flags[@]}"} 2>&1 | tee "$log"
# Tiến trình test thoát giữa chừng vẫn trả mã 0, nên phải thấy dòng tổng kết.
grep -q "Test run with .* passed" "$log" || { echo "Test chưa chạy hết" >&2; exit 1; }
# Bản quét và ghi âm, qua lõi và sandbox thật.
swift build --package-path apps/macos --scratch-path target/swift --product gearo-ocr
swift build --package-path apps/macos --scratch-path target/swift --product gearo-asr
GEARO_HELPERS="$PWD/target/swift/debug" cargo test --locked -q -p gfw-host --test scans -- --ignored
