#!/bin/bash
# Đo app macOS thật: mở 5 lần, rồi trả lời một câu dài bằng model đang chọn.
# bench-macos.sh <thư mục dữ liệu test>. Số in ra là của máy đang chạy.
set -euo pipefail
cd "$(dirname "$0")/.."
data=$1
swift build -c release --package-path apps/macos --scratch-path target/swift-bench -Xswiftc -DGEARO_BENCH >/dev/null
cargo build --release --locked -q -p gfw-host
bin=target/swift-bench/release; cp target/release/gearo-core "$bin/"
now() { python3 -c 'import time;print(int(time.time()*1000))'; }
for i in 1 2 3 4 5; do
  GEARO_WORK_DATA=$data GEARO_WORK_TIMING=$(now) "$bin/GearoForWork" & pid=$!
  if [ "$i" = 5 ]; then
    sleep 4; c0=$(ps -o time= -p $pid); sleep 10; c1=$(ps -o time= -p $pid)
    echo "để yên: rss_kb $(ps -o rss= -p $pid) cpu $c0 -> $c1 trong 10 s"
  else sleep 2; fi
  kill -TERM $pid; wait $pid 2>/dev/null || true
done
GEARO_WORK_DATA=$data GEARO_WORK_TIMING=$(now) GEARO_WORK_FRAMES=1 \
  GEARO_BENCH_ASK="Viết hướng dẫn 12 mục về bảo trì máy in văn phòng, mỗi mục hai câu." "$bin/GearoForWork" & pid=$!
sleep 12; c0=$(ps -o time= -p $pid); sleep 20; c1=$(ps -o time= -p $pid)
echo "đang trả lời: rss_kb $(ps -o rss= -p $pid) cpu $c0 -> $c1 trong 20 s"
kill -TERM $pid; wait $pid 2>/dev/null || true
