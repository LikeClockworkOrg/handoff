#!/bin/bash
# Screenshots of the real app for the README's "What's new" animation (scripts/whats-new.py).
#
#   scripts/whats-new-shots.sh [out-dir]      (default /tmp/handoff-whats-new)
#
# Drives the installed Handoff on a fresh data folder, as the end-to-end suites do: makes a brand
# in Settings, records a supplier-invoice task three times (once with a second approval, once
# saving the remittance from email), builds the procedure, exports it in the brand with its video
# overview, follows it, and shares it through a shared library folder. Captures each screen as it
# really looks, and the outputs themselves: the branded web page in Safari, the PDF's first page,
# frames of the video. Hides other apps and turns Stage Manager off while it runs, and puts both
# back. About twelve minutes; needs the end-to-end test's permissions; hands off the Mac.

set -u
cd "$(dirname "$0")/.."
ROOT=$(pwd)
E2E=$ROOT/scripts/e2e
APP=/Applications/Handoff.app
TASK="Pay a supplier invoice"
RUNDIR=${1:-/tmp/handoff-whats-new}
DATA=$RUNDIR/data
WORK=$RUNDIR/work
EXPORT=$RUNDIR/export
SHOTS=$RUNDIR/shots
BIN=$RUNDIR/bin
CLICKS=$RUNDIR/clicks.jsonl
DISPLAYS=$RUNDIR/displays.json
LOG=$RUNDIR/shots.log
DB=$DATA/handoff.db
for d in data export shots; do
  if [ -e "$RUNDIR/$d" ]; then mv "$RUNDIR/$d" "$RUNDIR/$d.old.$(date +%s)"; fi
done
mkdir -p "$DATA" "$WORK" "$EXPORT" "$SHOTS" "$BIN"
: >"$CLICKS"
source "$E2E/lib.sh"
# Handoff hides its windows from screen captures; these screenshots need them.
HANDOFF_EXTRA_ENV=HANDOFF_SHOW_IN_CAPTURE=1
preflight
command -v pdftoppm >/dev/null || die "missing tool: pdftoppm (brew install poppler)"
swiftc -O -o "$BIN/probe-video" "$E2E/probe-video.swift" 2>/dev/null || die "building the video probe"

# Work window on the left of the main display, Handoff on the right.
WORK_B=(40 60 1160 840)   # x1 y1 x2 y2
HAND_X=1200 HAND_Y=60 HAND_W=500 HAND_H=780

# ---- a clean desktop, put back on exit --------------------------------------------------------

STAGE=$(defaults read com.apple.WindowManager GloballyEnabled 2>/dev/null || echo 0)
HIDDEN=$(osascript -e 'tell application "System Events" to get name of every process whose visible is true and background only is false' \
  | tr ',' '\n' | sed 's/^ *//' | grep -vxE 'Safari|Handoff|handoff|Finder' | paste -sd '|' -)
restore() {
  [ "$STAGE" = 1 ] && defaults write com.apple.WindowManager GloballyEnabled -bool true
  IFS='|' read -ra apps <<<"$HIDDEN"
  for a in "${apps[@]}"; do
    [ -n "$a" ] && osascript -e "tell application \"System Events\" to set visible of process \"$a\" to true" >/dev/null 2>&1
  done
  log "desktop restored (Stage Manager $STAGE; shown again: $HIDDEN)"
}
trap restore EXIT
defaults write com.apple.WindowManager GloballyEnabled -bool false
IFS='|' read -ra apps <<<"$HIDDEN"
for a in "${apps[@]}"; do
  [ -n "$a" ] && osascript -e "tell application \"System Events\" to set visible of process \"$a\" to false" >/dev/null 2>&1
done
sleep 1

shot() { # shot <name> <x y w h>: a region in global points
  screencapture -x -o -R "$2,$3,$4,$5" "$SHOTS/$1.png" && log "shot $1"
}
shot_handoff() { shot "$1" $HAND_X $HAND_Y $HAND_W $HAND_H; }
shot_work() { shot "$1" "${WORK_B[0]}" "${WORK_B[1]}" $((WORK_B[2] - WORK_B[0])) $((WORK_B[3] - WORK_B[1])); }
place_handoff() {
  osascript -e "tell application \"System Events\" to tell process \"Handoff\" to set position of window \"Handoff\" to {$HAND_X, $HAND_Y}" \
    -e "tell application \"System Events\" to tell process \"Handoff\" to set size of window \"Handoff\" to {$HAND_W, $HAND_H}" >/dev/null
}
has_win() { [ "$(osascript -e "tell application \"System Events\" to tell process \"$1\" to count (windows whose name contains \"$2\")" 2>/dev/null)" -gt 0 ] 2>/dev/null; }
close_own() { has_win "$1" "$2" && close_win "$1" "$2"; return 0; }

# ---- demo pages and a logo --------------------------------------------------------------------

page() { # page <file> <title> <body html>
  cat >"$WORK/$1" <<EOF
<!doctype html><html><head><meta charset="utf-8"><title>$2</title><style>
body{font:19px/1.45 -apple-system,sans-serif;margin:0;color:#1d1d1f;background:#fff}
header{background:#0f3d57;color:#fff;padding:16px 36px;font-weight:600;font-size:21px}
main{padding:22px 36px}h1{font-size:28px;margin:0 0 14px}
button{font:inherit;font-size:18px;padding:11px 20px;margin:8px 12px 8px 0;border-radius:8px;border:1px solid #c8c8cd;background:#f5f5f7}
button.primary{background:#0a63d6;border-color:#0a63d6;color:#fff}
input{font:inherit;padding:9px 12px;border:1px solid #c8c8cd;border-radius:8px;width:240px;margin-right:12px}
.status{font-weight:600;color:#1a6531;margin-left:6px}</style></head><body>$3</body></html>
EOF
}
page portal.html "Supplier Portal" '<header>Supplier Portal</header><main><h1>Invoices awaiting approval</h1><p>Acme Ltd, invoice 1042, £1,250.00, PO-7731</p>
<button class="primary" onclick="s.textContent=&quot;Approved&quot;">Approve invoice</button><button onclick="s.textContent=&quot;Downloaded&quot;">Download remittance</button><span class="status" id="s"></span></main>'
page approvals.html "Finance approvals" '<header>Finance approvals</header><main><h1>Second approval</h1><p>Invoices over £1,000 need a second approver.</p>
<button class="primary" onclick="s.textContent=&quot;Requested&quot;">Request second approval</button><span class="status" id="s"></span></main>'
page email.html "Remittance advice - Inbox" '<header>Inbox</header><main><h1>Remittance advice</h1><p>From: accounts@acme.example</p>
<button onclick="s.textContent=&quot;Saved&quot;">Save attachment</button><span class="status" id="s"></span></main>'
page ledger.html "Remittance ledger" '<header>Remittance ledger</header><main><h1>Ledger</h1><input id="ref" aria-label="Reference" placeholder="Reference"><span class="status" id="sv"></span>
<script>addEventListener("keydown",e=>{if(e.metaKey&&e.key==="s"){e.preventDefault();sv.textContent="Saved"}})</script></main>'

# The demo brand's logo: "NORTHWIND FINANCE" in white on deep green, drawn with Safari.
page logo.html "logo" '<div id="l" style="display:inline-flex;align-items:center;gap:14px;background:#0b5d3b;color:#fff;padding:18px 26px;border-radius:12px;font:700 30px -apple-system,sans-serif;letter-spacing:.04em"><span style="display:inline-block;width:34px;height:34px;border-radius:50%;background:#f4c542"></span>NORTHWIND FINANCE</div>'

show_page() { # show_page <file> <title>
  open -a Safari "$WORK/$1"; sleep 2.5
  raise_win Safari "$2"
  set_bounds Safari "${WORK_B[@]}"
  sleep 0.8
}

for t in "Supplier Portal" "Finance approvals" "Remittance advice" "Remittance ledger" "logo"; do close_own Safari "$t"; done
show_page logo.html "logo"
# Capture the page, then cut out exactly the green box: find it in the pixels (via BMP, which
# Python reads without libraries) and crop with sips.
shot_work logo-page
mv "$SHOTS/logo-page.png" "$WORK/logo-page.png"
sips -s format bmp "$WORK/logo-page.png" --out "$WORK/logo-page.bmp" >/dev/null
read -r ox oy cw ch <<<"$(python3 - "$WORK/logo-page.bmp" <<'PY'
import struct, sys
d = open(sys.argv[1], 'rb').read()
off, = struct.unpack_from('<I', d, 10); w, h = struct.unpack_from('<ii', d, 18); bpp, = struct.unpack_from('<H', d, 28)
step = bpp // 8; row = (w * step + 3) & ~3; top_down = h < 0; h = abs(h)
xs, ys = [], []
for y in range(h):
    r = d[off + (y if not top_down else y) * row: off + (y if not top_down else y) * row + w * step]
    for x in range(0, w, 2):
        b, g, red = r[x * step], r[x * step + 1], r[x * step + 2]
        if abs(red - 11) < 18 and abs(g - 93) < 18 and abs(b - 59) < 18:
            xs.append(x); ys.append(y if top_down else h - 1 - y)
print(min(xs), min(ys), max(xs) - min(xs) + 1, max(ys) - min(ys) + 1)
PY
)" || die "finding the logo"
sips -c "$ch" "$cw" --cropOffset "$oy" "$ox" "$WORK/logo-page.png" --out "$WORK/logo.png" >/dev/null || die "cropping the logo"
log "logo ${cw}x${ch} at $ox,$oy"
close_own Safari "logo"

# ---- 1. a brand, made in Settings -------------------------------------------------------------

start_handoff
place_handoff
front Handoff
ax press Handoff AXRadioButton Settings >/dev/null; sleep 1
ax show Handoff AXButton "New brand…" >/dev/null; sleep 0.4
ax press Handoff AXButton "New brand…" >/dev/null || die "New brand"
sleep 1
fill() { # fill <field label> <text>
  ax show Handoff AXTextField "$1" >/dev/null; sleep 0.4
  read -r fx fy fw fh <<<"$(rect_of Handoff AXTextField "$1")" || die "the field '$1'"
  click_at $((fx + fw / 2)) $((fy + fh / 2)) "$1"
  printf '%s' "$2" | pbcopy
  osascript -e 'tell application "System Events" to keystroke "v" using command down' >/dev/null
  sleep 0.3
}
fill "Name" "Northwind Finance"
fill "Organisation" "Northwind Finance"
fill "Footer line" "Internal use only"
ax press Handoff AXButton "Save" >/dev/null || die "Save the brand"
sleep 1.5
BRAND=$(q "select id from brand limit 1")
SETTINGS=$(python3 -c "
import json, sys
b = json.loads(sys.argv[1]); b.update(accent='#0b5d3b', text='#1f2933', muted='#5b6770', heading_font='source-serif-4', body_font='inter', logo=sys.argv[2])
print(json.dumps(b))" "$(q "select settings from brand where id = $BRAND")" "$WORK/logo.png")
sqlite3 "$DB" "update brand set settings = '$SETTINGS' where id = $BRAND" || die "the brand's colours, fonts and logo"
# Settings again, the brand open in the editor with its preview.
ax press Handoff AXRadioButton Record >/dev/null; sleep 0.5
ax press Handoff AXRadioButton Settings >/dev/null; sleep 1
ax show Handoff AXButton "Edit" >/dev/null; sleep 0.3
ax press Handoff AXButton "Edit" >/dev/null; sleep 1.5
ax show Handoff AXStaticText "Colours" >/dev/null; sleep 0.6
shot_handoff brand-editor
ax show Handoff AXButton "Export a sample PDF" >/dev/null; sleep 0.6
shot_handoff brand-preview
ax press Handoff AXButton "Cancel" >/dev/null; sleep 0.5

# ---- 2. three recordings ----------------------------------------------------------------------

record_run() { # record_run <usual | second | email>
  local v=$1
  front Handoff
  ax press Handoff AXRadioButton Record >/dev/null; sleep 1
  click_at $(read -r x y w h <<<"$(rect_of Handoff AXTextField Task)"; echo $((x + w / 2)) $((y + h / 2))) "task field"
  shortcut a
  type_text "$TASK"
  cliclick kp:esc
  ax press Handoff AXButton Record >/dev/null || die "Record button"
  wait_for 10 sh -c "osascript -l JavaScript '$E2E/ax.js' text Handoff | grep -q 'active time'" || die "recording did not start"
  show_page portal.html "Supplier Portal"
  click_el Safari AXButton "Approve invoice" || die "approve"
  sleep 9
  if [ "$v" = second ]; then
    show_page approvals.html "Finance approvals"
    click_el Safari AXButton "Request second approval" || die "second approval"
    sleep 9
  fi
  if [ "$v" = email ]; then
    show_page email.html "Remittance advice"
    click_el Safari AXButton "Save attachment" || die "save attachment"
  else
    show_page portal.html "Supplier Portal"
    click_el Safari AXButton "Download remittance" || die "download"
  fi
  sleep 9
  show_page ledger.html "Remittance ledger"
  click_el Safari AXTextField "Reference" || die "reference"
  type_text "Acme 1042 paid"
  shortcut s
  sleep 3
  front Handoff
  ax press Handoff AXButton Stop >/dev/null || die "Stop"
  wait_for 10 rect_of Handoff AXButton "Review" || die "finished screen"
  for t in "Supplier Portal" "Finance approvals" "Remittance advice" "Remittance ledger"; do close_own Safari "$t"; done
  ax press Handoff AXButton Review >/dev/null || die "Review button"
  sleep 2
  write_guide "$(q "select id from run order by started_at desc limit 1")"
  log "recorded the $v run"
}
record_run usual
record_run second
record_run email

# ---- 3. the procedure, exported in the brand with its video -----------------------------------

front Handoff
place_handoff
ax press Handoff AXRadioButton Library >/dev/null; sleep 1.5
shot_handoff library
ax press Handoff AXButton Procedure >/dev/null || die "Procedure button"
sleep 1.5
ax press Handoff AXButton "Build the procedure" >/dev/null || die "Build the procedure"
wait_for 300 sh -c "[ \$(sqlite3 'file:$DB?mode=ro' 'select count(*) from procedure') -gt 0 ]" || die "the procedure was not built"
sleep 2
shot_handoff procedure-1
# The step only some runs had, and the two ways of saving the remittance.
ax show Handoff AXStaticText "Request second approval in Finance approvals" >/dev/null; sleep 0.8
shot_handoff procedure-2
ax show Handoff AXStaticText "Save the invoice attachment" >/dev/null; sleep 0.8
shot_handoff procedure-3
ax show Handoff AXButton "Export procedure…" >/dev/null; sleep 0.4
ax press Handoff AXCheckBox "Also make a video overview" >/dev/null || die "the video switch"
sleep 0.6
ax show Handoff AXButton "Export procedure…" >/dev/null; sleep 0.4
shot_handoff export-options
ax press Handoff AXButton "Export procedure…" >/dev/null || die "Export procedure"
sleep 2
front Handoff
choose_folder "$EXPORT"
wait_for 60 sh -c "ls '$EXPORT'/*procedure*/guide.md" || die "export folder"
OUT=$(dirname "$(ls "$EXPORT"/*procedure*/guide.md | head -n 1)")
wait_for 240 test -f "$OUT/overview.mp4" || die "the video overview"
wait_for 20 sh -c "osascript -l JavaScript '$E2E/ax.js' text Handoff | grep -q 'Video saved'"
sleep 1
ax show Handoff AXButton "Change length" >/dev/null; sleep 0.5
shot_handoff export-done
ax press Handoff AXButton "Change length" >/dev/null; sleep 1.2
shot_handoff video-lengths
ax press Handoff AXButton "Cancel" >/dev/null; sleep 0.5

# The video: its opening card and a few steps.
DUR=$("$BIN/probe-video" "$OUT/overview.mp4" | sed -n 's/^duration //p')
for t in 1.2 4.5 9 14 19; do
  python3 -c "import sys; sys.exit(0 if float('$t') < float('$DUR') - 1 else 1)" || continue
  "$BIN/probe-video" "$OUT/overview.mp4" "$t" "$SHOTS/video-$t.png" >/dev/null && log "frame video-$t"
done

# The branded web page and the PDF's first page.
show_page "../export/$(basename "$OUT")/guide.html" "$TASK"
sleep 1
shot_work guide-html
osascript -e 'tell application "System Events" to key code 121' >/dev/null; sleep 1
shot_work guide-html-2
pdftoppm -r 110 -f 1 -l 1 -png "$OUT/guide.pdf" "$SHOTS/pdf" && mv "$SHOTS"/pdf-*1.png "$SHOTS/pdf-1.png" && log "pdf page 1"
close_own Safari "$TASK"

# ---- 4. following the guide -------------------------------------------------------------------

front Handoff
ax show Handoff AXButton "Follow" >/dev/null; sleep 0.3
ax press Handoff AXButton "Follow" >/dev/null || die "Follow"
sleep 3
# Only the guide and the work in the picture: Handoff's main window out of the way.
osascript -e 'tell application "System Events" to tell process "Handoff" to set value of attribute "AXMinimized" of window "Handoff" to true' >/dev/null 2>&1
show_page portal.html "Supplier Portal"
osascript -e "tell application \"System Events\" to tell process \"Handoff\" to set position of window \"Follow the guide\" to {1200, $HAND_Y}" >/dev/null 2>&1
sleep 1
shot follow-1 40 60 1600 780
AX_WIN="Follow the guide" osascript -l JavaScript "$E2E/ax.js" press Handoff AXButton Next >/dev/null 2>&1
sleep 1.5
shot follow-2 40 60 1600 780
osascript -e 'tell application "System Events" to tell process "Handoff" to click button 1 of (first window whose name is "Follow the guide")' >/dev/null 2>&1
close_own Safari "Supplier Portal"
sleep 1

# ---- 5. a shared library ----------------------------------------------------------------------

osascript -e 'tell application "System Events" to tell process "Handoff" to set value of attribute "AXMinimized" of window "Handoff" to false' >/dev/null 2>&1
sleep 1

sqlite3 "$DB" "insert into setting(key, value) values('shared_library', '$EXPORT') on conflict(key) do update set value = excluded.value"
front Handoff
place_handoff
ax press Handoff AXRadioButton Settings >/dev/null; sleep 0.5
ax press Handoff AXRadioButton Library >/dev/null; sleep 2
ax show Handoff AXStaticText "Shared library" >/dev/null; sleep 0.5
shot_handoff library-shared
SR=$(rect_of Handoff AXTextField "Search" || rect_of Handoff AXSearchField "Search" || echo "$((HAND_X + 40)) $((HAND_Y + 130)) 300 20")
click_at $(read -r x y w h <<<"$SR"; echo $((x + w / 2)) $((y + h / 2))) "search"
type_text "remittance"
sleep 2
shot_handoff search

# ---- clean up ---------------------------------------------------------------------------------

osascript -e 'tell application "Handoff" to quit' >/dev/null 2>&1
sleep 2
open -a "$APP"   # back on the user's own library
log "done: $SHOTS"
ls "$SHOTS"
