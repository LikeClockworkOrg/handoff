#!/bin/bash
# End-to-end test of short clips on macOS, on a fresh data folder.
#
#   scripts/mac-e2e-clip.sh
#
# Needs what scripts/mac-e2e.sh needs. About three minutes.
#
# Records a drag that a still cannot show (moving a slider in Safari) and a click, writes and
# exports the guide, and checks the drag was kept with quick frames, the step has a looping clip
# (images/step-NN-clip.gif with several frames) in guide.md, guide.html and playbook.json, and the
# PDF says where the animation is.

set -u
cd "$(dirname "$0")/.."
ROOT=$(pwd)
E2E=$ROOT/scripts/e2e
APP=/Applications/Handoff.app
TASK="Set a supplier's approval limit"
BASE=${HANDOFF_E2E_DIR:-/tmp/handoff-e2e}
RUNDIR=$BASE/clip-$(date +%Y%m%d-%H%M%S)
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
clang -O2 -framework ApplicationServices -o "$BIN/hiddrag" "$E2E/hiddrag.c" || die "building the drag helper"

cat >"$WORK/limit.html" <<'HTML'
<!doctype html><html><head><meta charset="utf-8"><title>Approval limit</title><style>
body{font:20px -apple-system,sans-serif;margin:60px;color:#1d1d1f}input[type=range]{width:600px}
button{font:inherit;padding:10px 22px}</style></head>
<body><h1>Acme Ltd: approval limit</h1>
<p><input type="range" min="0" max="10000" step="100" value="0" aria-label="Approval limit"
 oninput="v.textContent=this.value"> £<span id="v">0</span></p>
<button onclick="st.textContent='Saved'">Save limit</button> <span id="st"></span></body></html>
HTML

start_handoff
front Handoff
ax press Handoff AXRadioButton Record >/dev/null; sleep 1
click_at $(read -r x y w h <<<"$(rect_of Handoff AXTextField Task)"; echo $((x + w / 2)) $((y + h / 2))) "task field"
type_text "$TASK"
cliclick kp:esc
ax press Handoff AXButton Record >/dev/null || die "Record button"
wait_for 10 sh -c "osascript -l JavaScript '$E2E/ax.js' text Handoff | grep -q 'active time'" || die "recording did not start"
open -a Safari "$WORK/limit.html"; sleep 3
raise_win Safari "Approval limit"
set_bounds Safari 60 80 1100 760
sleep 1.5
front Safari
# Drag the slider from its start, slowly, over about two seconds.
read -r sx sy sw sh <<<"$(rect_of Safari AXSlider "Approval limit")" || die "the slider"
y=$((sy + sh / 2)); x=$((sx + 8))
"$BIN/hiddrag" "$x" "$y" "$((x + 400))" "$y" 2000
sleep 9
click_el Safari AXButton "Save limit" || die "Save limit"
sleep 3
front Handoff
ax press Handoff AXButton Stop >/dev/null || die "Stop"
wait_for 10 rect_of Handoff AXButton "Review" || die "finished screen"
ax press Handoff AXButton Review >/dev/null || die "Review"
sleep 2
RUN=$(q "select id from run order by started_at desc limit 1")

DRAG=$(q "select payload from event where run_id = $RUN and kind = 'drag'")
CLIPS=$(q "select count(*) from frame where run_id = $RUN and trigger = 'clip'")
log "drag: $DRAG; quick frames: $CLIPS"
[ -n "$DRAG" ] && ok "the drag is kept, with where it went" || bad "the drag is kept"
[ "$CLIPS" -ge 5 ] && ok "quick frames were taken during it ($CLIPS)" || bad "quick frames were taken during it ($CLIPS)"

write_guide "$RUN"
export_guide
CLIP=$(ls "$OUT"/images/step-*-clip.gif 2>/dev/null | head -n 1)
[ -n "$CLIP" ] && ok "the step has a clip ($(basename "$CLIP"))" || bad "the step has a clip"
[ -n "$CLIP" ] && check "the clip is a looping animation of several frames" python3 -c "
d=open('$CLIP','rb').read(); n=d.count(bytes([0x21,0xF9]))
assert d.startswith(b'GIF89a') and b'NETSCAPE2.0' in d and n >= 3, n
print(n, 'frames')"
grep -q "clip.gif" "$OUT/guide.md" && ok "guide.md shows the clip" || bad "guide.md shows the clip"
grep -q "data:image/gif;base64" "$OUT/guide.html" && ok "guide.html embeds the clip" || bad "guide.html embeds the clip"
check "playbook.json names the clip" python3 -c "import json; assert any(s.get('clip') for s in json.load(open('$OUT/playbook.json'))['steps'])"
pdftotext "$OUT/guide.pdf" - | grep -q "short animation" && ok "the PDF says where the animation is" || bad "the PDF says where the animation is"

osascript -e 'tell application "Handoff" to quit' >/dev/null 2>&1
summary
[ "$FAIL" -eq 0 ]
