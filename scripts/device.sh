#!/bin/sh
# Manage perchd on a Car Thing over adb. Non-persistent: perchd runs from /tmp, so a reboot
# returns the device to whatever it ran before (stock / DeskThing).
#
#   scripts/device.sh up [--build]   build (optional), push, stop the stock UI, start perchd
#   scripts/device.sh down           stop perchd, restart the stock Weston + Chromium UI
#   scripts/device.sh shot [out.png] screenshot of the panel (landscape)
#   scripts/device.sh log            tail perchd's log
#   scripts/device.sh bench          full-frame benchmark on the device
#   scripts/device.sh install        make perchd the boot UI (stock OS; keeps copies of what it changes)
#   scripts/device.sh uninstall      restore the stock boot UI (Weston + Chromium / DeskThing client)
#   scripts/device-backup.sh         full verified backup (do this before install)
set -e
cd "$(dirname "$0")/.."

find_adb() {
  for c in "$ADB" "$(command -v adb 2>/dev/null)" /opt/homebrew/bin/adb /usr/local/bin/adb /Applications/DeskThing.app/Contents/Resources/mac/adb; do
    [ -n "$c" ] && [ -x "$c" ] && { echo "$c"; return; }
  done
  echo "adb not found: install android-platform-tools or set ADB=/path/to/adb" >&2; exit 1
}
ADB=$(find_adb)
BIN="${PERCHD_BIN:-target/aarch64-unknown-linux-musl/release/perchd}"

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
    "$ADB" shell 'killall perchd 2>/dev/null; sleep 0.5; /etc/init.d/S51Weston start; sleep 2; supervisorctl start chromium superbird backlight'
    echo "stock UI restored"
    ;;
  shot)
    out="${2:-perch-shot.png}"
    "$ADB" shell "P=/usr/bin/perchd; [ -x \$P ] || P=/tmp/perchd; \$P shot /tmp/_shot.png" >/dev/null
    "$ADB" pull /tmp/_shot.png "$out.portrait.png" >/dev/null
    if command -v sips >/dev/null; then sips -r 270 "$out.portrait.png" --out "$out" >/dev/null; rm "$out.portrait.png";
    elif command -v convert >/dev/null; then convert "$out.portrait.png" -rotate 270 "$out"; rm "$out.portrait.png";
    else mv "$out.portrait.png" "$out"; fi
    echo "$out"
    ;;
  install)
    [ -f "$BIN" ] || cargo build --release -p perchd --target aarch64-unknown-linux-musl
    "$ADB" push "$BIN" /tmp/perchd >/dev/null
    "$ADB" shell 'set -e
      mount -o remount,rw /
      trap "mount -o remount,ro / 2>/dev/null" EXIT
      cp /tmp/perchd /usr/bin/perchd.new && chmod 755 /usr/bin/perchd.new && mv /usr/bin/perchd.new /usr/bin/perchd
      [ -f /etc/supervisord.conf.stock ] || cp /etc/supervisord.conf /etc/supervisord.conf.stock
      # stock UI off at boot: chromium + superbird programs, and Weston (renamed so rcS skips it)
      sed -i "/^\[program:chromium\]/,/^\[/ s/^autostart=true/autostart=false/; /^\[program:superbird\]/,/^\[/ s/^autostart=true/autostart=false/" /etc/supervisord.conf
      [ -f /etc/init.d/S51Weston ] && mv /etc/init.d/S51Weston /etc/init.d/off.S51Weston || true
      mkdir -p /etc/supervisor.d
      printf "[program:perchd]\ncommand=/usr/bin/perchd\nautostart=true\nautorestart=true\nstartsecs=2\npriority=90\nredirect_stderr=true\nstdout_logfile=/var/log/perchd.log\nstdout_logfile_maxbytes=512KB\nstdout_logfile_backups=1\n" > /etc/supervisor.d/perchd.conf
      sync'
    "$ADB" shell 'supervisorctl stop chromium superbird >/dev/null 2>&1; killall weston perchd 2>/dev/null; sleep 1; supervisorctl reread >/dev/null; supervisorctl update >/dev/null; supervisorctl status perchd'
    echo "installed: perchd now starts at boot (undo: scripts/device.sh uninstall)"
    ;;
  uninstall)
    "$ADB" shell 'set -e
      mount -o remount,rw /
      trap "mount -o remount,ro / 2>/dev/null" EXIT
      [ -f /etc/supervisord.conf.stock ] && cp /etc/supervisord.conf.stock /etc/supervisord.conf
      [ -f /etc/init.d/off.S51Weston ] && mv /etc/init.d/off.S51Weston /etc/init.d/S51Weston || true
      rm -f /etc/supervisor.d/perchd.conf /usr/bin/perchd
      sync'
    "$ADB" shell 'supervisorctl stop perchd >/dev/null 2>&1; supervisorctl reread >/dev/null; supervisorctl update >/dev/null; /etc/init.d/S51Weston start; sleep 2; supervisorctl start chromium superbird backlight'
    echo "stock boot UI restored"
    ;;
  log) "$ADB" shell 'tail -n 50 -f /tmp/perchd.log /var/log/perchd.log 2>/dev/null' ;;
  bench) "$ADB" shell "$stop_stock; /tmp/perchd bench" ;;
  *) sed -n '2,14p' "$0"; exit 2 ;;
esac
