#!/bin/sh
# Shows site/download.html as the WordPress page would, without publishing anything: the latest
# release's details come from the private repository (in place of the public mirror's), and
# Google Chrome screenshots the block as a Mac (Safari, which cannot tell the chip), an Apple
# silicon Mac (Chrome), Windows, Linux and a phone would see it. Also one with GitHub unreachable.
#
#   scripts/preview-download-page.sh [out folder]     default: target/download-preview
#
# Needs gh, signed in, and Google Chrome.
set -eu
cd "$(dirname "$0")/.."
out=${1:-target/download-preview}
mkdir -p "$out"
out=$(cd "$out" && pwd)
profile=$(mktemp -d)
trap 'rm -rf "$profile"' EXIT
chrome="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
[ -x "$chrome" ] || chrome=$(command -v google-chrome || command -v chromium)

gh api repos/LikeClockworkOrg/handoff/releases/latest > "$out/release.json"

for view in mac mac-arm windows linux phone offline; do
  python3 -I - "$out" "$view" <<'PY'
import json, sys, pathlib
out, view = pathlib.Path(sys.argv[1]), sys.argv[2]
release = json.loads((out / "release.json").read_text())
platform = {"mac": ("MacIntel", None), "mac-arm": ("MacIntel", ("macOS", "arm")),
            "windows": ("Win32", ("Windows", "x86")), "linux": ("Linux x86_64", ("Linux", "x86")),
            "phone": ("iPhone", None), "offline": ("MacIntel", None)}[view]
uad = "undefined" if platform[1] is None else (
    "({platform: %s, getHighEntropyValues: () => Promise.resolve({architecture: %s})})"
    % (json.dumps(platform[1][0]), json.dumps(platform[1][1])))
fetch = ("() => Promise.reject(new Error('offline'))" if view == "offline" else
         "() => Promise.resolve({ok: true, json: () => Promise.resolve(%s)})" % json.dumps(release))
stub = f"""<script>
window.fetch = {fetch};
Object.defineProperty(Navigator.prototype, 'platform', {{get: () => {json.dumps(platform[0])}}});
Object.defineProperty(Navigator.prototype, 'userAgentData', {{get: () => {uad}}});
Object.defineProperty(Navigator.prototype, 'maxTouchPoints', {{get: () => {5 if view == 'phone' else 0}}});
</script>"""
block = pathlib.Path("site/download.html").read_text()
page = f"""<!doctype html><html><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Raleway:wght@600&family=Roboto:wght@400;600&display=swap">
<style>body{{margin:0;background:#fff;color:#7a7a7a;font-family:Roboto,sans-serif;font-size:16px}}
main{{padding:48px max(16px,4vw)}}</style>{stub}</head>
<body><main>{block}</main></body></html>"""
(out / f"{view}.html").write_text(page)
# Chrome will not make a window as narrow as a phone: the phone view is a 390-pixel frame.
if view == "phone":
    (out / "phone-frame.html").write_text(
        '<!doctype html><body style="margin:0;background:#ddd">'
        '<iframe src="phone.html" style="width:390px;height:1500px;border:0;background:#fff"></iframe>')
PY
  page=$view
  [ "$view" = phone ] && page=phone-frame
  width=1100
  "$chrome" --headless=new --user-data-dir="$profile" --hide-scrollbars --disable-gpu --virtual-time-budget=4000 \
    --window-size=$width,1500 --screenshot="$out/$view.png" "file://$out/$page.html" >/dev/null 2>&1
  echo "$out/$view.png"
done
