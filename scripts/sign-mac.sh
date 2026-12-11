#!/bin/sh
# Sign perch-hub with a stable identity so macOS privacy grants (Accessibility for the
# push-to-talk shortcut and paste) survive rebuilds. Unsigned (ad-hoc) builds get a new
# identity every time they're compiled, and macOS quietly drops the permission.
#
#   scripts/sign-mac.sh [binary ...]        default: target/release/perch-hub
#
# Uses $PERCH_SIGN_ID if set, else the first "Developer ID Application" or "Apple Development"
# certificate in your keychain. With none, it leaves the binary as it is (and says so).
set -e
cd "$(dirname "$0")/.."
[ "$(uname)" = Darwin ] || exit 0
[ $# -gt 0 ] || set -- target/release/perch-hub
ID=${PERCH_SIGN_ID:-$(security find-identity -v -p codesigning 2>/dev/null | sed -n 's/.*"\(Developer ID Application:[^"]*\)".*/\1/p' | head -1)}
[ -n "$ID" ] || ID=$(security find-identity -v -p codesigning 2>/dev/null | sed -n 's/.*"\(Apple Development:[^"]*\)".*/\1/p' | head -1)
if [ -z "$ID" ]; then
  echo "sign-mac: no signing certificate found; perch-hub stays ad-hoc signed (re-grant Accessibility after each rebuild)"
  exit 0
fi
for b in "$@"; do
  codesign --force --timestamp=none --identifier io.ampm.perch-hub --sign "$ID" "$b"
  echo "sign-mac: signed $b as io.ampm.perch-hub ($ID)"
done
