#!/usr/bin/env bash
set -euo pipefail

if [ $# -lt 2 ]; then
  echo "usage: $0 <screen-frame.png|screen-clip.mp4> <out.png|out.webp> [black|light] [hero|flat]" >&2
  exit 2
fi

src=$(realpath "$1")
out=$(realpath -m "$2")
shell=${3:-black}
pose=${4:-hero}
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

cp -r "$root/site/docs/assets" "$work/assets"
awk -v svg="$here/brick.svg" '/@@SVG@@/{while((getline l < svg)>0)print l;next}{print}' "$here/brick.html" > "$work/brick.html"

# A local Open Sans keeps the render off the network, which headless Chromium cannot always reach.
fonts=""
for d in ${OPEN_SANS_DIR:-} "$HOME"/.rustup/toolchains/*/share/doc/rust/html/*/fonts; do
  if compgen -G "$d/open-sans-v17-all-charsets-700-*.woff2" >/dev/null; then fonts=$d; break; fi
done
if [ -n "$fonts" ]; then
  mkdir "$work/fonts"
  : > "$work/fonts.css"
  for w in 400:regular 600:600 700:700 800:800; do
    f=$(compgen -G "$fonts/open-sans-v17-all-charsets-${w#*:}-*.woff2" | head -n1)
    cp "$f" "$work/fonts/open-sans-${w%%:*}.woff2"
    printf '@font-face{font-family:"Open Sans";font-weight:%s;src:url(fonts/open-sans-%s.woff2) format("woff2")}\n' "${w%%:*}" "${w%%:*}" >> "$work/fonts.css"
  done
  sed -i 's#<link rel="stylesheet" href="https://fonts.googleapis.com[^>]*>#<link rel="stylesheet" href="fonts.css">#' "$work/brick.html"
else
  echo "no local Open Sans found, loading it from Google Fonts" >&2
fi

shoot() {
  cp "$1" "$work/screen.png"
  rm -f "$2"
  "${CHROMIUM:-chromium}" --headless=new --no-sandbox --disable-gpu --hide-scrollbars \
    --window-size=960,600 --force-device-scale-factor=2 --default-background-color=00000000 \
    --screenshot="$2" "file://$work/brick.html?shell=$shell&pose=$pose" 2> "$work/chromium.log" \
    || { cat "$work/chromium.log" >&2; exit 1; }
  [ -s "$2" ] || { cat "$work/chromium.log" >&2; exit 1; }
}

case "$src" in
  *.mp4)
    mkdir "$work/frames" "$work/shots"
    ffmpeg -v error -i "$src" \
      -vf "select=not(mod(n\,2)),scale=1024:-2:flags=lanczos,pad=1024:768:0:(oh-ih)/2:black" \
      -fps_mode vfr "$work/frames/%03d.png"
    for f in "$work/frames"/*.png; do
      shoot "$f" "$work/shots/$(basename "$f")"
    done
    rm -f "$out"
    ffmpeg -v error -framerate 30 -i "$work/shots/%03d.png" -c:v libwebp_anim -pix_fmt yuva420p \
      -quality 82 -compression_level 4 -loop 0 "$out"
    ;;
  *) shoot "$src" "$out" ;;
esac
echo "$out"
