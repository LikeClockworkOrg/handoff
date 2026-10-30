#!/bin/bash
# Screenshots of the real app for the README animation (scripts/how-it-works.py).
#
#   scripts/readme-shots.sh [out-dir]      (default /tmp/handoff-readme)
#
# Drives the installed Handoff on a fresh data folder, the way scripts/mac-e2e.sh does, through
# three runs of a demo task in Safari, and captures each screen as it really looks: Settings with
# an exclusion, Record, recording, a note, the paused state, Review (Check, Guide, Export), the
# exported guide and the Library. Also saves where the clicked controls are, so the animation's
# cursor lands on them. For clean screenshots it hides other apps and turns Stage Manager off
# while it runs, and puts both back afterwards. Takes about six minutes and needs the same
# permissions as the end-to-end test; keep hands off the Mac while it runs.

set -u
cd "$(dirname "$0")/.."
ROOT=$(pwd)
E2E=$ROOT/scripts/e2e
APP=/Applications/Handoff.app
TASK="Monthly supplier invoices"
NOTE="Only approve when the purchase order number matches the invoice."
RUNDIR=${1:-/tmp/handoff-readme}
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
: >"$RUNDIR/targets.jsonl"
source "$E2E/lib.sh"
# Handoff hides its window from screen captures while it records; these screenshots need it.
HANDOFF_EXTRA_ENV=HANDOFF_SHOW_IN_CAPTURE=1
preflight

# Work window on the left of the main display, Handoff on the right.
WORK_B=(40 60 1160 840)   # x1 y1 x2 y2
HAND_X=1200 HAND_Y=60 HAND_W=500 HAND_H=780

# ---- a clean desktop, put back on exit --------------------------------------------------------

STAGE=$(defaults read com.apple.WindowManager GloballyEnabled 2>/dev/null || echo 0)
HIDDEN=$(osascript -e 'tell application "System Events" to get name of every process whose visible is true and background only is false' \
  | tr ',' '\n' | sed 's/^ *//' | grep -vxE 'Safari|Handoff|Finder' | paste -sd '|' -)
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

shot() { # shot <name> <x y w h>: a region in global points, at the display's full resolution
  screencapture -x -o -R "$2,$3,$4,$5" "$SHOTS/$1.png" && log "shot $1"
}
shot_handoff() { shot "$1" $HAND_X $HAND_Y $HAND_W $HAND_H; }
shot_work() { shot "$1" "${WORK_B[0]}" "${WORK_B[1]}" $((WORK_B[2] - WORK_B[0])) $((WORK_B[3] - WORK_B[1])); }
where() { # where <name> <role> <label>: a Safari control's box inside the work shot, in points
  local r x y w h
  r=$(rect_of Safari "$2" "$3") || { log "not found: $3"; return 1; }
  read -r x y w h <<<"$r"
  printf '{"name":"%s","x":%s,"y":%s,"w":%s,"h":%s}\n' "$1" $((x - WORK_B[0])) $((y - WORK_B[1])) "$w" "$h" >>"$RUNDIR/targets.jsonl"
}
place_handoff() {
  osascript -e "tell application \"System Events\" to tell process \"Handoff\" to set position of window 1 to {$HAND_X, $HAND_Y}" \
    -e "tell application \"System Events\" to tell process \"Handoff\" to set size of window 1 to {$HAND_W, $HAND_H}" >/dev/null
}
has_win() { # has_win <process> <part of the title>
  [ "$(osascript -e "tell application \"System Events\" to tell process \"$1\" to count (windows whose name contains \"$2\")" 2>/dev/null)" -gt 0 ] 2>/dev/null
}
# Close a window (a Safari tab) this script opened, only when it is there and in front:
# close_win alone would press Cmd+W on whatever window of that app is in front.
close_own() { has_win "$1" "$2" && close_win "$1" "$2"; return 0; }

# ---- demo pages -------------------------------------------------------------------------------

page() { # page <file> <title> <body html>
  cat >"$WORK/$1" <<EOF
<!doctype html><html><head><meta charset="utf-8"><title>$2</title><style>
body{font:19px/1.45 -apple-system,sans-serif;margin:0;color:#1d1d1f;background:#fff}
header{background:#0f3d57;color:#fff;padding:16px 36px;font-weight:600;font-size:21px}
main{padding:22px 36px}h1{font-size:28px;margin:0 0 14px}h2{font-size:21px;margin:26px 0 10px}
table{border-collapse:collapse;width:100%;margin-bottom:18px}td,th{text-align:left;padding:10px 10px;border-bottom:1px solid #e3e3e8}
th{font-size:14px;color:#6e6e73;text-transform:uppercase;letter-spacing:.04em}
.due{color:#c4261a;font-weight:600}.paid{color:#1a6531}
button{font:inherit;font-size:18px;padding:11px 20px;margin-right:12px;border-radius:8px;border:1px solid #c8c8cd;background:#f5f5f7}
button.primary{background:#0a63d6;border-color:#0a63d6;color:#fff}
input{font:inherit;padding:9px 12px;border:1px solid #c8c8cd;border-radius:8px;width:240px;margin-right:12px}
.status{font-weight:600;color:#1a6531;margin-left:6px}li{margin:14px 0}a{color:#0a63d6}
.doc{max-width:560px;margin:30px auto;border:1px solid #e3e3e8;padding:28px 36px;font-size:18px}</style></head><body>$3</body></html>
EOF
}
page portal.html "Supplier Portal" '<header>Supplier Portal</header><main><h1>Invoices awaiting approval</h1>
<table><tr><th>Supplier</th><th>Invoice</th><th>PO</th><th>Amount</th><th>Status</th></tr>
<tr><td>Acme Ltd</td><td>1042</td><td>PO-7731</td><td>£1,250.00</td><td class="due" id="st">Due</td></tr>
<tr><td>Northwind</td><td>1043</td><td>PO-7740</td><td>£860.50</td><td class="paid">Paid</td></tr>
<tr><td>Globex</td><td>1039</td><td>PO-7702</td><td>£2,315.00</td><td class="paid">Paid</td></tr></table>
<button class="primary" onclick="st.textContent=&quot;Approved&quot;;st.className=&quot;paid&quot;">Approve invoice 1042</button><button onclick="dl.textContent=&quot;remittance-1042.pdf downloaded&quot;">Download remittance</button><span class="status" id="dl"></span>
<h2>Remittance ledger</h2><input id="ref" placeholder="Reference" aria-label="Reference"><span class="status" id="sv"></span>
<p style="color:#6e6e73;font-size:16px">Press ⌘S to save the ledger.</p>
<script>addEventListener("keydown",e=>{if(e.metaKey&&e.key==="s"){e.preventDefault();sv.textContent="Saved to the ledger"}})</script></main>'
page news.html "Morning Headlines" '<header>Morning Headlines</header><main><h1>Today</h1><ul>
<li><a href="#">Rail strike called off after late-night talks</a></li><li><a href="#">Rates held at 4.25%</a></li>
<li><a href="#">Local team wins the cup</a></li><li><a href="#">Weather: light rain, clearing later</a></li></ul></main>'
page payslip.html "payslip-october-2026.pdf" '<div class="doc"><h1>Payslip, October</h1><p>Gross pay £4,210.00<br>Tax £797.50<br><b>Net pay £3,412.50</b></p></div>'

open_page() { # open_page <file> <title>: in the work window, in front
  open -a Safari "$WORK/$1"; sleep 2.5
  raise_win Safari "$2"
  set_bounds Safari "${WORK_B[@]}"
  sleep 0.5
}

# ---- 1. Handoff on a fresh folder, an exclusion -----------------------------------------------

close_own Safari "How Handoff works"
close_own Safari "Supplier Portal"
start_handoff
place_handoff
ax press Handoff AXRadioButton "Window title" >/dev/null
sleep 0.5
click_at $(read -r x y w h <<<"$(rect_of Handoff AXTextField "")"; echo $((x + w / 2)) $((y + h / 2))) "exclusion field"
type_text payslip
ax press Handoff AXButton Add >/dev/null
sleep 1
shot_handoff settings
ax press Handoff AXRadioButton Record >/dev/null

# ---- 2. the runs ------------------------------------------------------------------------------

begin_run() {
  front Handoff
  ax press Handoff AXRadioButton Record >/dev/null; sleep 1
  click_at $(read -r x y w h <<<"$(rect_of Handoff AXTextField Task)"; echo $((x + w / 2)) $((y + h / 2))) "task field"
  shortcut a
  type_text "$TASK"
  sleep 0.5
  cliclick kp:esc
  sleep 0.5
}
press_record() {
  ax press Handoff AXButton Record >/dev/null || die "Record button"
  wait_for 10 sh -c "osascript -l JavaScript '$E2E/ax.js' text Handoff | grep -q 'active time'" || die "recording did not start"
}
stop_run() {
  front Handoff
  ax press Handoff AXButton Stop >/dev/null || die "Stop button"
  wait_for 10 rect_of Handoff AXButton "Count without reviewing" || die "finished screen"
}
portal_work() { # approve, download, type the reference and save; $1: pause between actions
  click_el Safari AXButton "Approve invoice 1042" || die "approve"
  sleep "$1"
  click_el Safari AXButton "Download remittance" || die "download"
  sleep "$1"
  click_el Safari AXTextField "Reference" || die "reference field"
  type_text "PO-7731 paid"
  sleep 0.6
  shortcut s
  sleep 1
}

for n in 1 2; do
  begin_run
  press_record
  open_page portal.html "Supplier Portal"
  portal_work $((3 + n * 3))
  sleep $((n * 4))
  stop_run
  ax press Handoff AXButton "Count without reviewing" >/dev/null
  sleep 1
  close_own Safari "Supplier Portal"
  log "quick run $n done"
done

# The run the animation shows.
open_page portal.html "Supplier Portal"
begin_run
shot_handoff record-ready
shot_work work-portal
press_record
sleep 1.5
raise_win Safari "Supplier Portal"
sleep 1
shot_handoff rec-0
where approve AXButton "Approve invoice 1042"
where download AXButton "Download remittance"
where reference AXTextField "Reference"

click_el Safari AXButton "Approve invoice 1042" || die "approve"
sleep 2.5
shot_work work-approved
shot_handoff rec-1
sleep 2
click_el Safari AXButton "Download remittance" || die "download"
sleep 2.5
shot_work work-downloaded
shot_handoff rec-2
click_el Safari AXTextField "Reference" || die "reference field"
type_text "PO-7731 paid"
sleep 1
shot_work work-typed
shortcut s
sleep 2
shot_work work-saved
shot_handoff rec-3

# A note, typed in Handoff while recording.
front Handoff
ax press Handoff AXButton "Add a note" >/dev/null || die "Add a note"
sleep 0.8
click_at $(read -r x y w h <<<"$(rect_of Handoff AXTextArea "")"; echo $((x + w / 2)) $((y + h / 2))) "note field"
type_text "$NOTE"
sleep 0.6
shot_handoff rec-note
ax press Handoff AXButton "Save note" >/dev/null || die "Save note"
sleep 1
shot_handoff rec-4

# A detour: the news.
open_page news.html "Morning Headlines"
where headline AXLink "Rail strike called off after late-night talks"
click_el Safari AXLink "Rail strike called off after late-night talks" || true
sleep 4
shot_work work-news
shot_handoff rec-5
close_own Safari "Morning Headlines"

# The excluded window.
open_page payslip.html "payslip-october-2026"
sleep 2
shot_work work-payslip
shot_handoff rec-paused
sleep 4
close_own Safari "payslip-october-2026"
sleep 1

raise_win Safari "Supplier Portal"
sleep 2.5
shot_handoff rec-6
stop_run
shot_handoff finished

# ---- 3. Review: Check, Guide, Export ----------------------------------------------------------

RUN=$(q "select id from run order by started_at desc limit 1")
ax press Handoff AXButton Review >/dev/null || die "Review button"
sleep 2.5
place_handoff
shot_handoff review-check
write_guide "$RUN"
sleep 1
shot_handoff review-guide
cliclick "m:$((HAND_X + HAND_W / 2)),$((HAND_Y + HAND_H / 2))"
for i in 2 3 4; do
  for _ in 1 2 3 4 5; do osascript -e 'tell application "System Events" to key code 121' >/dev/null; done
  sleep 0.8
  shot_handoff "review-guide-$i"
done
export_guide
shot_handoff review-export

# The exported guide, in the browser.
open_page "../export/$(basename "$OUT")/guide.html" "$TASK"
sleep 1
shot_work guide-html
for i in 2 3; do
  osascript -e 'tell application "System Events" to key code 121' >/dev/null
  sleep 1
  shot_work "guide-html-$i"
done
cp "$OUT/playbook.json" "$SHOTS/playbook.json"
cp -R "$OUT/images" "$SHOTS/export-images"

# ---- 4. Library -------------------------------------------------------------------------------

front Handoff
ax press Handoff AXRadioButton Library >/dev/null
sleep 1.5
shot_handoff library
handoff_text | grep -i "usually" | head -n 2 | tee -a "$LOG"
q "select (idx + 1) || '. ' || title || case when detour then '  [detour]' else '' end from step where run_id=$RUN order by idx" | tee "$SHOTS/steps.txt"

# ---- clean up ---------------------------------------------------------------------------------

close_own Safari "$TASK"
close_own Safari "Supplier Portal"
osascript -e 'tell application "Handoff" to quit' >/dev/null 2>&1
sleep 2
open -a "$APP"   # back on the user's own library
cp "$RUNDIR/targets.jsonl" "$SHOTS/targets.jsonl"
log "done: $SHOTS"
ls "$SHOTS"
