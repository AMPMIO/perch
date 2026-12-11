#!/bin/sh
# Manage perchd on a Car Thing over adb. Non-persistent: perchd runs from /tmp, so a reboot
# returns the device to whatever it ran before (stock / DeskThing).
#
#   scripts/device.sh up [--build]   build (optional), push, stop the stock UI, start perchd
#   scripts/device.sh down           stop perchd, restart the stock Weston + Chromium UI
#   scripts/device.sh shot [out.png] screenshot of the panel (landscape)
#   scripts/device.sh log            tail perchd's log
#   scripts/device.sh bench          full-frame benchmark on the device
set -e
cd "$(dirname "$0")/.."

find_adb() {
  for c in "$ADB" "$(command -v adb 2>/dev/null)" /Applications/DeskThing.app/Contents/Resources/mac/adb; do
    [ -n "$c" ] && [ -x "$c" ] && { echo "$c"; return; }
  done
  echo "adb not found: install android-platform-tools or set ADB=/path/to/adb" >&2; exit 1
}
ADB=$(find_adb)
BIN=target/aarch64-unknown-linux-musl/release/perchd

stop_stock='supervisorctl stop chromium superbird >/dev/null 2>&1; /etc/init.d/S51Weston stop >/dev/null 2>&1;
  killall perchd perch 2>/dev/null; i=0; while pgrep -x weston >/dev/null && [ $i -lt 50 ]; do sleep 0.1; i=$((i+1)); done'

case "$1" in
  up)
    if [ "$2" = "--build" ]; then cargo build --release -p perchd --target aarch64-unknown-linux-musl; fi
    "$ADB" push "$BIN" /tmp/perchd >/dev/null
    "$ADB" shell "$stop_stock; chmod +x /tmp/perchd; start-stop-daemon -S -b -m -p /tmp/perchd.pid -x /bin/sh -- -c 'exec /tmp/perchd > /tmp/perchd.log 2>&1'"
    "$ADB" forward tcp:7777 tcp:7777 >/dev/null
    echo "perchd up (adb forward tcp:7777 -> device:7777)"
    ;;
  down)
    "$ADB" shell 'killall perchd 2>/dev/null; sleep 0.5; /etc/init.d/S51Weston start; sleep 2; supervisorctl start chromium superbird'
    echo "stock UI restored"
    ;;
  shot)
    out="${2:-perch-shot.png}"
    "$ADB" shell "/tmp/perchd shot /tmp/_shot.png" >/dev/null
    "$ADB" pull /tmp/_shot.png "$out.portrait.png" >/dev/null
    if command -v sips >/dev/null; then sips -r 270 "$out.portrait.png" --out "$out" >/dev/null; rm "$out.portrait.png";
    elif command -v convert >/dev/null; then convert "$out.portrait.png" -rotate 270 "$out"; rm "$out.portrait.png";
    else mv "$out.portrait.png" "$out"; fi
    echo "$out"
    ;;
  log) "$ADB" shell 'tail -n 50 -f /tmp/perchd.log' ;;
  bench) "$ADB" shell "$stop_stock; /tmp/perchd bench" ;;
  *) sed -n '2,12p' "$0"; exit 2 ;;
esac
