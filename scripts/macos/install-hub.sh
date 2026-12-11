#!/bin/sh
# Run perch-hub at login on macOS (LaunchAgent), restarted if it exits.
#   scripts/macos/install-hub.sh            install + start
#   scripts/macos/install-hub.sh uninstall  stop + remove
# Logs: ~/Library/Logs/perch-hub.log   Config: ~/.config/perch/hub.toml
set -e
cd "$(dirname "$0")/../.."
LABEL=io.ampm.perch-hub
PLIST="$HOME/Library/LaunchAgents/$LABEL.plist"
BIN="$(pwd)/target/release/perch-hub"

if [ "$1" = "uninstall" ]; then
  launchctl bootout "gui/$(id -u)/$LABEL" 2>/dev/null || true
  rm -f "$PLIST"
  echo "perch-hub LaunchAgent removed"
  exit 0
fi

[ -x "$BIN" ] || cargo build --release -p perch-hub
mkdir -p "$HOME/Library/LaunchAgents" "$HOME/Library/Logs"
cat > "$PLIST" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>$LABEL</string>
  <key>ProgramArguments</key><array><string>$BIN</string></array>
  <key>WorkingDirectory</key><string>$(pwd)</string>
  <key>EnvironmentVariables</key><dict>
    <key>PATH</key><string>/opt/homebrew/bin:/usr/local/bin:$HOME/.local/bin:/usr/bin:/bin:/usr/sbin:/sbin</string>
  </dict>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>ThrottleInterval</key><integer>5</integer>
  <key>StandardOutPath</key><string>$HOME/Library/Logs/perch-hub.log</string>
  <key>StandardErrorPath</key><string>$HOME/Library/Logs/perch-hub.log</string>
</dict>
</plist>
EOF
launchctl bootout "gui/$(id -u)/$LABEL" 2>/dev/null || true
launchctl bootstrap "gui/$(id -u)" "$PLIST"
echo "perch-hub runs at login now (logs: ~/Library/Logs/perch-hub.log)"
