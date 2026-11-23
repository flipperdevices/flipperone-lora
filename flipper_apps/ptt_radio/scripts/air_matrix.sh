#!/usr/bin/env bash
# Over-the-air loopback between two boards, one mode at a time.
#
#   ./air_matrix.sh [/dev/ttyACM0] [/dev/ttyACM2] [highest low ...]
#
# Starts the RX role first so the receiver is listening before the transmitter
# keys up, then reports what each side saw. Both roles are the real Rust link.
set -u
TX=${1:-/dev/ttyACM0}
RX=${2:-/dev/ttyACM2}
shift 2 2>/dev/null || true
MODES=${*:-"highest high medium low lowest"}
BIN=${BIN:-./target/debug/examples/air_check}
OUT=${OUT:-/tmp/air_matrix}
mkdir -p "$OUT"

fail=0
for mode in $MODES; do
  echo "########## $mode ##########"
  "$BIN" --role rx --port "$RX" --mode "$mode" --seconds 11 --record "$OUT/$mode.wav" \
    > "$OUT/$mode.rx.log" 2>&1 &
  rx_pid=$!
  sleep 4
  if ! "$BIN" --role tx --port "$TX" --mode "$mode" --seconds 5 > "$OUT/$mode.tx.log" 2>&1; then
    echo "TX FAILED"
    tail -3 "$OUT/$mode.tx.log"
    fail=1
  else
    tail -2 "$OUT/$mode.tx.log"
  fi
  wait "$rx_pid" || fail=1
  tail -3 "$OUT/$mode.rx.log"
  if [ -s "$OUT/$mode.wav" ]; then
    ls -l "$OUT/$mode.wav" | awk '{print "wav", $5, "bytes"}'
  else
    echo "no recording"
    fail=1
  fi
done
echo "----"
if [ "$fail" -eq 0 ]; then echo "RESULT: OK"; else echo "RESULT: FAILED"; fi
exit "$fail"
