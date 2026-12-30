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
# Máy chưa cài tiếng Việt cho Đọc chính tả (như máy của GitHub) thì gearo-asr thoát với mã 4: bỏ riêng
# bài ghi âm và nói rõ, không tính là đạt. Mã khác thì vẫn chạy bài đó, để lỗi thật hiện ra.
skip=()
code=0
target/swift/debug/gearo-asr crates/documents/tests/fixtures/ghi-am-du-lieu-test.m4a "$log" || code=$?
[ "$code" = 4 ] && skip=(--skip recordings_become_searchable_with_times)
GEARO_HELPERS="$PWD/target/swift/debug" cargo test --locked -q -p gfw-host --test scans -- --ignored ${skip[@]+"${skip[@]}"}
if [ "$code" = 4 ]; then
  message="CHƯA KIỂM THỬ: chuyển ghi âm thành chữ, vì máy này chưa có bộ nhận dạng giọng nói tiếng Việt"
  if [ -n "${GITHUB_ACTIONS:-}" ]; then echo "::warning::$message"; else echo "$message"; fi
fi
