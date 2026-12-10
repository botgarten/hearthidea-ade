#!/bin/sh
# Renders src-tauri/icons/source/app-icon.svg (headless Chrome) and regenerates every app icon.
set -eu
cd "$(dirname "$0")/.."
chrome="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
"$chrome" --headless=new --disable-gpu --hide-scrollbars --default-background-color=00000000 \
  --window-size=1024,1024 --screenshot="$tmp/icon.png" "file://$PWD/src-tauri/icons/source/app-icon.svg" >/dev/null 2>&1
npx tauri icon "$tmp/icon.png" -o src-tauri/icons >/dev/null
rm -rf src-tauri/icons/android src-tauri/icons/ios  # desktop only
sips -z 128 128 "$tmp/icon.png" --out public/app-icon.png >/dev/null
echo "icons written"
