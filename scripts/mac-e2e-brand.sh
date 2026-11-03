#!/bin/bash
# End-to-end test of branding on macOS, on a fresh data folder (docs/plan-branding.md).
#
#   scripts/mac-e2e-brand.sh
#
# Needs what scripts/mac-e2e.sh needs, and pdffonts and pdfimages (brew poppler). About six
# minutes.
#
# Makes a brand in Settings (name, organisation and footer typed and saved there; its colours,
# fonts and logo then set in the saved preset, as the system colour picker and font menus cannot
# be driven), records a task in Safari, and exports it with the video overview on. Then checks the
# brand reached every format: the web page (accent, embedded fonts, logo, organisation, footer),
# the PDF (its fonts embedded, the logo on page 1), the Word file (its fonts and colours), the
# Markdown (logo and credit), the screenshots (the marker's colour, via the PNG the video is not),
# the video (the accent on the progress line, the logo on the opening card), and the Follow window
# (the logo). Then switches back to Handoff's look and checks the next export is Handoff's again.

set -u
cd "$(dirname "$0")/.."
ROOT=$(pwd)
E2E=$ROOT/scripts/e2e
APP=/Applications/Handoff.app
TASK="Approve a supplier invoice"
BASE=${HANDOFF_E2E_DIR:-/tmp/handoff-e2e}
RUNDIR=$BASE/brand-$(date +%Y%m%d-%H%M%S)
DATA=$RUNDIR/data
WORK=$RUNDIR/work
EXPORT=$RUNDIR/export
BIN=$RUNDIR/bin
CLICKS=$RUNDIR/clicks.jsonl
DISPLAYS=$RUNDIR/displays.json
LOG=$RUNDIR/e2e.log
DB=$DATA/handoff.db
mkdir -p "$DATA" "$WORK" "$EXPORT" "$BIN"
: >"$CLICKS"
source "$E2E/lib.sh"
trap close_test_tabs EXIT
preflight
for tool in pdffonts pdfimages; do command -v "$tool" >/dev/null || die "missing tool: $tool (brew install poppler)"; done
swiftc -O -o "$BIN/probe-video" "$E2E/probe-video.swift" 2>/dev/null || die "building the video probe"

# A logo: a green bar with a magenta square, easy to find in a frame.
python3 - "$WORK/logo.png" <<'PY'
import struct, sys, zlib
w, h = 240, 80
rows = b''.join(b'\x00' + b''.join((b'\xff\x00\xff' if 20 <= x < 80 and 20 <= y < 60 else b'\x0a\x7c\x3e') for x in range(w)) for y in range(h))
chunk = lambda t, d: struct.pack('>I', len(d)) + t + d + struct.pack('>I', zlib.crc32(t + d) & 0xffffffff)
open(sys.argv[1], 'wb').write(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(rows)) + chunk(b'IEND', b''))
PY

cat >"$WORK/portal.html" <<'HTML'
<!doctype html><html><head><meta charset="utf-8"><title>Acme supplier portal</title><style>
body{font:20px -apple-system,sans-serif;margin:60px;color:#1d1d1f}button{font:inherit;padding:10px 22px}</style></head>
<body><h1>Acme supplier portal</h1>
<p><button onclick="inv.hidden=false">Open invoices</button></p>
<div id="inv" hidden><p>Invoice 1042 from Northwind: £4,200</p>
<p><button onclick="st.textContent='Approved'">Approve invoice</button> <span id="st"></span></p></div>
</body></html>
HTML

start_handoff

# ---- the brand, made in Settings ----
front Handoff
ax press Handoff AXRadioButton Settings >/dev/null; sleep 1
ax show Handoff AXButton "New brand…" >/dev/null; sleep 0.4
ax press Handoff AXButton "New brand…" >/dev/null || die "New brand button"
sleep 1
fill() { # fill <field label> <text>
  ax show Handoff AXTextField "$1" >/dev/null; sleep 0.4
  read -r fx fy fw fh <<<"$(rect_of Handoff AXTextField "$1")" || die "the field '$1'"
  click_at $((fx + fw / 2)) $((fy + fh / 2)) "$1"
  printf '%s' "$2" | pbcopy
  osascript -e 'tell application "System Events" to keystroke "v" using command down' >/dev/null
  sleep 0.3
}
fill "Name" "Acme"
fill "Organisation" "Acme Ltd"
fill "Footer line" "Internal use only"
ax show Handoff AXButton "Save" >/dev/null; sleep 0.3
ax press Handoff AXButton "Save" >/dev/null || die "Save the brand"
sleep 1.5
BRAND=$(q "select id from brand where name = 'Acme'")
[ -n "$BRAND" ] && ok "Settings: the brand is saved with its name" || die "Settings: the brand is saved"
q "select settings from brand where id = $BRAND" | grep -q '"organisation":"Acme Ltd"' && q "select settings from brand where id = $BRAND" | grep -q '"footer":"Internal use only"' \
  && ok "Settings: its organisation and footer are saved" || bad "Settings: its organisation and footer are saved"
[ "$(q "select value from setting where key = 'brand'")" = "$BRAND" ] && ok "Settings: the first brand is used for exports" || bad "Settings: the first brand is used for exports"
handoff_text | grep -q "Acme Ltd" && ok "Settings: the brand is listed" || bad "Settings: the brand is listed"

# Colours, fonts and logo, in the saved preset.
SETTINGS=$(python3 -c "
import json, sys
b = json.loads(sys.argv[1]); b.update(accent='#0a7c3e', text='#222222', marker='#ff00ff', heading_font='inter', body_font='source-serif-4', logo=sys.argv[2])
print(json.dumps(b))" "$(q "select settings from brand where id = $BRAND")" "$WORK/logo.png")
sqlite3 "$DB" "update brand set settings = '$SETTINGS' where id = $BRAND" || die "setting the brand's colours, fonts and logo"

# ---- a recorded task, exported in the brand with its video ----
ax press Handoff AXRadioButton Record >/dev/null; sleep 1
click_at $(read -r x y w h <<<"$(rect_of Handoff AXTextField Task)"; echo $((x + w / 2)) $((y + h / 2))) "task field"
type_text "$TASK"
cliclick kp:esc
ax press Handoff AXButton Record >/dev/null || die "Record button"
wait_for 10 sh -c "osascript -l JavaScript '$E2E/ax.js' text Handoff | grep -q 'active time'" || die "recording did not start"
open -a Safari "$WORK/portal.html"; sleep 3
raise_win Safari "Acme supplier portal"
set_bounds Safari 60 80 1100 760
sleep 1.5
front Safari
click_el Safari AXButton "Open invoices" || die "Open invoices"
sleep 4
click_el Safari AXButton "Approve invoice" || die "Approve invoice"
sleep 3
front Handoff
ax press Handoff AXButton Stop >/dev/null || die "Stop"
wait_for 10 rect_of Handoff AXButton "Review" || die "finished screen"
ax press Handoff AXButton Review >/dev/null || die "Review"
sleep 2
RUN=$(q "select id from run order by started_at desc limit 1")
write_guide "$RUN"
ax press Handoff AXRadioButton "3 Export" >/dev/null; sleep 1
handoff_text | grep -q "^Brand" && ok "Export: the Brand menu is there" || bad "Export: the Brand menu is there"
ax press Handoff AXCheckBox "Also make a video overview" >/dev/null || die "the video switch"
sleep 0.5
export_guide
wait_for 180 test -f "$OUT/overview.mp4" || die "overview.mp4 made"
sleep 2

# ---- every format ----
HTML="$OUT/guide.html"
grep -q -- "--accent:#0a7c3e;" "$HTML" && grep -q -- "--text:#222222;" "$HTML" && ok "web page: the brand's colours" || bad "web page: the brand's colours"
grep -q 'font-family:"BrandHeading"' "$HTML" && grep -q 'font-family:"BrandBody"' "$HTML" && ok "web page: the brand's fonts embedded" || bad "web page: the brand's fonts embedded"
grep -q '<img class="brand-logo" alt="Acme Ltd"' "$HTML" && ok "web page: the logo" || bad "web page: the logo"
grep -q "by Acme Ltd:" "$HTML" && grep -q "<footer>Internal use only. Made with Handoff." "$HTML" && ok "web page: organisation and footer" || bad "web page: organisation and footer"
head -1 "$OUT/guide.md" | grep -qF "![Logo](images/logo.png)" && grep -q "by Acme Ltd" "$OUT/guide.md" && ok "Markdown: the logo line and the credit" || bad "Markdown: the logo line and the credit"
FONTS=$(pdffonts "$OUT/guide.pdf" 2>/dev/null)
log "PDF fonts: $(printf '%s' "$FONTS" | awk 'NR>2 {print $1}' | tr '\n' ' ')"
printf '%s' "$FONTS" | grep -q "Inter-Bold" && printf '%s' "$FONTS" | grep -q "SourceSerif4-Regular" && ! printf '%s' "$FONTS" | grep -q NotoSans \
  && ok "PDF: the brand's fonts are embedded, Noto Sans is not" || bad "PDF: the brand's fonts are embedded"
P1=$(pdfimages -f 1 -l 1 -list "$OUT/guide.pdf" 2>/dev/null | awk 'NR>2' | awk '$4 < 400 && $5 < 200' | wc -l | tr -d ' ')
[ "$P1" -ge 1 ] && ok "PDF: the logo is on page 1" || bad "PDF: the logo is on page 1"
pdftotext "$OUT/guide.pdf" - | grep -q "Internal use only" && ok "PDF: the footer line" || bad "PDF: the footer line"
STYLES=$(unzip -p "$OUT/guide.docx" word/styles.xml)
printf '%s' "$STYLES" | grep -q 'w:ascii="Inter"' && printf '%s' "$STYLES" | grep -q 'w:ascii="Source Serif 4"' && printf '%s' "$STYLES" | grep -q '0A7C3E' \
  && ok "Word: the brand's fonts and accent in its styles" || bad "Word: the brand's fonts and accent in its styles"
[ "$(unzip -l "$OUT/guide.docx" | grep -c 'word/media/image')" -ge 2 ] && ok "Word: the logo and the screenshots" || bad "Word: the logo and the screenshots"
[ -f "$OUT/brand.json" ] && [ -f "$OUT/images/logo.png" ] && ok "the export keeps its brand (brand.json, images/logo.png)" || bad "the export keeps its brand"
grep -q "(marked)" "$OUT/guide.md" && ok "the guide does not call a magenta marker red" || bad "the guide does not call a magenta marker red"

# The video: the accent on the progress line, the logo's magenta on the opening card.
read -r _ r g b <<<"$("$BIN/probe-video" "$OUT/overview.mp4" 1.0 "$RUNDIR/card.png" pixel 0 1 | grep pixel)"
log "video progress line: $r $g $b"
[ "$r" -lt 50 ] && [ "$g" -gt 90 ] && [ "$g" -lt 160 ] && [ "$b" -lt 100 ] && ok "video: the progress line in the brand's accent" || bad "video: the progress line in the brand's accent ($r $g $b)"
FOUND=$(python3 - "$BIN/probe-video" "$OUT/overview.mp4" "$RUNDIR/card.png" <<'PY'
import subprocess, sys
probe, video, png = sys.argv[1:]
# The logo sits centred above the title on the opening card: look for its magenta square.
for y in range(150, 330, 6):
    for x in range(560, 720, 6):
        out = subprocess.run([probe, video, "1.0", png, "pixel", str(x), str(y)], capture_output=True, text=True).stdout
        line = [l for l in out.splitlines() if l.startswith("pixel")]
        if line:
            r, g, b = map(int, line[0].split()[1:])
            if r > 200 and b > 200 and g < 80:
                print(f"{x},{y}"); sys.exit()
PY
)
[ -n "$FOUND" ] && ok "video: the logo on the opening card (at $FOUND)" || bad "video: the logo on the opening card"

# The Follow window: the guide's logo in its header.
ax press Handoff AXButton "Follow this guide" >/dev/null || die "Follow this guide"
sleep 3
# The window is kept out of screen captures, so the logo is read from its accessibility: an image
# named for the organisation, drawn at the header's height (a missing image has no size).
read -r _ _ lw lh <<<"$(AX_WIN="Follow the guide" osascript -l JavaScript "$E2E/ax.js" find Handoff AXImage "Acme Ltd" 2>/dev/null)"
[ "${lh:-0}" -ge 20 ] && ok "Follow window: the guide's logo (${lw}x${lh})" || bad "Follow window: the guide's logo"
osascript -e 'tell application "System Events" to tell process "Handoff" to click button 1 of (first window whose name is "Follow the guide")' >/dev/null 2>&1
sleep 1

# ---- back to Handoff's look ----
ax press Handoff AXRadioButton Settings >/dev/null; sleep 1
ax show Handoff AXRadioButton "Handoff" >/dev/null; sleep 0.3
ax press Handoff AXRadioButton "Handoff" >/dev/null || bad "Settings: choosing Handoff's look"
sleep 1
[ "$(q "select value from setting where key = 'brand'")" = "" ] && ok "Settings: Handoff's look is used for exports again" || bad "Settings: Handoff's look is used again"
ax press Handoff AXRadioButton Library >/dev/null; sleep 1
ax press Handoff AXButton "1 run" >/dev/null; sleep 1
ax press Handoff AXButton Review >/dev/null; sleep 2
rm -rf "$EXPORT"/*
export_guide
! grep -q "brand-logo\|BrandHeading\|Acme Ltd\|Internal use only" "$OUT/guide.html" && grep -q "with Handoff:" "$OUT/guide.html" && [ ! -f "$OUT/brand.json" ] \
  && ok "an export in Handoff's look has none of the brand" || bad "an export in Handoff's look has none of the brand"
pdffonts "$OUT/guide.pdf" 2>/dev/null | grep -q NotoSans && ok "and its PDF is in Noto Sans again" || bad "and its PDF is in Noto Sans again"

osascript -e 'tell application "Handoff" to quit' >/dev/null 2>&1
summary
[ "$FAIL" -eq 0 ]
