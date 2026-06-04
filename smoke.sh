#!/usr/bin/env bash
# Smoke test + timing: arranca un listener y verifica que portwarden lo ve.
set -uo pipefail
cd "$(dirname "$0")"
BIN="./target/release/portwarden"

python3 -m http.server 54321 >/dev/null 2>&1 &
PORT_PID=$!
sleep 1

echo "=== verify (listener 54321) ==="
"$BIN" --list | grep -E "PROTO|54321" | head

echo
echo "=== total sockets ==="
"$BIN" --list | tail -n +2 | wc -l

echo
echo "=== timing (3 corridas) ==="
for i in 1 2 3; do
  /usr/bin/time -f "%e s  %M KB" "$BIN" --list >/dev/null
done

kill "$PORT_PID" 2>/dev/null
echo "listener de prueba detenido"
