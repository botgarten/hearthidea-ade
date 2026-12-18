#!/bin/sh
# Renders scripts/og/card.html (headless Chrome) into the link preview images
# site/assets/og-en.jpg and og-de.jpg (1200×630, JPEG: WhatsApp ignores WebP previews and
# skips images much over 300 KB).
set -eu
cd "$(dirname "$0")/.."
chrome="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
for lang in en de; do
  "$chrome" --headless=new --disable-gpu --hide-scrollbars --force-device-scale-factor=1 \
    --allow-file-access-from-files --virtual-time-budget=3000 \
    --window-size=1200,630 --screenshot="$tmp/og-$lang.png" \
    "file://$PWD/scripts/og/card.html?lang=$lang" >/dev/null 2>&1
  sips -s format jpeg -s formatOptions 82 "$tmp/og-$lang.png" --out "site/assets/og-$lang.jpg" >/dev/null
  echo "site/assets/og-$lang.jpg: $(($(wc -c < "site/assets/og-$lang.jpg") / 1024)) KB"
done
