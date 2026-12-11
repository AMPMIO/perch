#!/bin/sh
# Build Perch.app: the hub (macOS), perchd (Car Thing), then the Tauri bundle with both inside.
#   apps/perch-app/build-app.sh   ->  apps/perch-app/src-tauri/target/release/bundle/macos/Perch.app
set -e
cd "$(dirname "$0")"
ROOT=$(cd ../.. && pwd)
(cd "$ROOT" && cargo build --release -p perch-hub && sh scripts/sign-mac.sh && cargo build --release -p perchd --target aarch64-unknown-linux-musl)
mkdir -p src-tauri/bundle
cp "$ROOT/target/release/perch-hub" src-tauri/bundle/perch-hub
cp "$ROOT/target/aarch64-unknown-linux-musl/release/perchd" src-tauri/bundle/perchd
[ -x node_modules/.bin/tauri ] || npm install --include=dev --no-fund --no-audit
npx tauri build
echo "built: $(pwd)/src-tauri/target/release/bundle/macos/Perch.app"
