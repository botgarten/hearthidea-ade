#!/bin/sh
# Renders scripts/promo/promo.html (headless Chrome) into the promo video:
#   site/assets/promo.mp4   1920×1080, 30 fps, for the website, releases and social media
#   site/assets/promo.webp  animated, 960×540, 15 fps, plays inline in the README
# Needs Google Chrome, Node 22+, ffmpeg and img2webp (brew install ffmpeg webp).
set -eu
cd "$(dirname "$0")/.."
chrome="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/full" "$tmp/small"

# Four browsers share the frames; `wait <pid>` passes on a failure of any of them.
pids=""
for part in 0 1 2 3; do
  node scripts/promo/render.mjs "$chrome" "$tmp/full" 30 "$part/4" &
  pids="$pids $!"
done
for pid in $pids; do wait "$pid"; done

ffmpeg -v error -y -framerate 30 -i "$tmp/full/%05d.jpg" -c:v libx264 -preset slow -crf 23 \
  -vf "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p" -colorspace bt709 -color_primaries bt709 -color_trc bt709 \
  -movflags +faststart site/assets/promo.mp4 &
mp4=$!
ffmpeg -v error -y -framerate 30 -i "$tmp/full/%05d.jpg" -vf "fps=15,scale=960:-1:flags=lanczos" "$tmp/small/%05d.png"
# 66.7 ms per frame: 67 ms is close enough.
img2webp -loop 0 -lossy -q 60 -m 4 -d 67 "$tmp"/small/*.png -o site/assets/promo.webp >/dev/null
wait "$mp4"
for f in promo.mp4 promo.webp; do
  echo "site/assets/$f: $(($(wc -c < "site/assets/$f") / 1024)) KB"
done
