#!/bin/sh
# Makes the promo video: records the app in demo mode (scripts/promo/capture.mjs), then renders
# scripts/promo/promo.html frame by frame.
#   site/assets/promo.mp4   1920×1080, 30 fps, for the website, releases and social media
#   site/assets/promo.webp  animated, 960×540, 15 fps, plays inline in the README
# Needs Google Chrome, Node 22+, ffmpeg and img2webp (brew install ffmpeg webp), npm install.
# PROMO_REC=<dir> keeps the recording there, to play promo.html?rec=file://<dir> in a browser.
set -eu
cd "$(dirname "$0")/.."
chrome="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
port="${PORT:-1431}"
tmp="$(mktemp -d)"
server=""
trap '[ -z "$server" ] || kill "$server" 2>/dev/null; rm -rf "$tmp"' EXIT
rec="${PROMO_REC:-$tmp/rec}"
mkdir "$tmp/full" "$tmp/small"

node_modules/.bin/vite --port "$port" --strictPort >"$tmp/vite.log" 2>&1 &
server=$!
tries=0
until curl -sf "http://localhost:$port/" >/dev/null; do
  tries=$((tries + 1))
  if [ "$tries" -gt 100 ] || ! kill -0 "$server" 2>/dev/null; then cat "$tmp/vite.log" >&2; exit 1; fi
  sleep 0.2
done
node scripts/promo/capture.mjs "$chrome" "http://localhost:$port" "$rec"
kill "$server"; server=""

# Four browsers share the frames; `wait <pid>` passes on a failure of any of them.
pids=""
for part in 0 1 2 3; do
  node scripts/promo/render.mjs "$chrome" "$rec" "$tmp/full" 30 "$part/4" &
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
