#!/bin/bash
# End-to-end test of scrolling on macOS, on a fresh data folder.
#
#   scripts/mac-e2e-scroll.sh
#
# Needs what scripts/mac-e2e.sh needs, plus dwebp (brew install webp). About five minutes.
#
# Records a long Safari page: a click at the top, a scroll down past a screenful, and a click on
# a button that was below the fold. Checks the scroll is kept as one movement down, that the
# guide says "Scroll down to “Confirm payment”", and that playbook.json gives the step's scroll.
# Then edits the guide: moves a step down and back, draws a box and a crop on a screenshot,
# splits a step and merges it again, and checks the exported picture.

set -u
cd "$(dirname "$0")/.."
ROOT=$(pwd)
E2E=$ROOT/scripts/e2e
APP=/Applications/Handoff.app
TASK="Confirm a supplier payment"
BASE=${HANDOFF_E2E_DIR:-/tmp/handoff-e2e}
RUNDIR=$BASE/scroll-$(date +%Y%m%d-%H%M%S)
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
clang -O2 -framework ApplicationServices -o "$BIN/hidscroll" "$E2E/hidscroll.c" || die "building the scroll helper"

# The buttons keep their names when clicked (the status shows beside them): a button that
# renames itself can be read after the click, and the check needs one name.
cat >"$WORK/payment.html" <<'HTML'
<!doctype html><html><head><meta charset="utf-8"><title>Supplier payment</title><style>
body{font:20px -apple-system,sans-serif;margin:60px;color:#1d1d1f}button{font:inherit;padding:10px 22px}
.filler{height:2600px;border-left:4px solid #e5e5ea;padding-left:16px;color:#6e6e73}</style></head>
<body><h1>Acme Ltd: payment run</h1><button onclick="opened.textContent='Opened'">Open the payment</button> <span id="opened"></span>
<div class="filler"><p>Invoice lines</p><p>Line 1: consulting</p><p>Line 2: travel</p></div>
<h2>Payment details</h2><p>Amount: 1,250.00</p>
<button onclick="done.textContent='Confirmed'">Confirm payment</button> <span id="done"></span></body></html>
HTML

start_handoff
front Handoff
ax press Handoff AXRadioButton Record >/dev/null; sleep 1
click_at $(read -r x y w h <<<"$(rect_of Handoff AXTextField Task)"; echo $((x + w / 2)) $((y + h / 2))) "task field"
type_text "$TASK"
cliclick kp:esc
ax press Handoff AXButton Record >/dev/null || die "Record button"
wait_for 10 sh -c "osascript -l JavaScript '$E2E/ax.js' text Handoff | grep -q 'active time'" || die "recording did not start"
open -a Safari "$WORK/payment.html"; sleep 3
raise_win Safari "Supplier payment"
set_bounds Safari 60 80 1100 760
sleep 1.5
click_el Safari AXButton "Open the payment" || die "first button"
sleep 1.5
# The pointer over the page, then scroll down well past a screenful.
read -r wx wy ww wh <<<"$(window_rect Safari)"
cliclick m:$((wx + ww / 2)),$((wy + wh / 2))
sleep 0.5
"$BIN/hidscroll" -120 30
sleep 2
click_el Safari AXButton "Confirm payment" || die "the button below the fold"
sleep 3
front Handoff
ax press Handoff AXButton Stop >/dev/null || die "Stop"
wait_for 10 rect_of Handoff AXButton "Review" || die "finished screen"
ax press Handoff AXButton Review >/dev/null || die "Review"
sleep 2
RUN=$(q "select id from run order by started_at desc limit 1")

SCROLLS=$(q "select payload from event where run_id = $RUN and kind = 'scroll'")
log "scroll events: $(echo "$SCROLLS" | tr '\n' ' ')"
[ "$(echo "$SCROLLS" | grep -c '"direction":"down"')" = 1 ] && ok "the scroll is kept as one movement down" \
  || bad "the scroll is kept as one movement down ($SCROLLS)"
check "it went more than a screenful" python3 -c "import json,sys; assert json.loads(sys.argv[1])['distance'] > 1000" "$(echo "$SCROLLS" | head -n 1)"
[ "$(q "select count(*) from event where run_id = $RUN and kind = 'scroll' and ts < (select max(ts) from event where run_id = $RUN and kind = 'click')")" = 1 ] \
  && ok "the scroll comes before the click it led to" || bad "the scroll comes before the click it led to"

write_guide "$RUN"
export_guide
grep -q "Scroll down to “Confirm payment”" "$OUT/guide.md" && ok "the guide says: Scroll down to “Confirm payment”" \
  || bad "the guide says: Scroll down to “Confirm payment” ($(grep -i scroll "$OUT/guide.md" | head -n 2 | tr '\n' ' '))"
check "playbook.json gives the step's scroll and what it led to" python3 -c "
import json; p=json.load(open('$OUT/playbook.json'))
s=[x for st in p['steps'] for x in st.get('scrolls', [])]
assert any(x['direction']=='down' and x['to']=='Confirm payment' for x in s), s"
grep -A3 -i "scroll" "$OUT/guide.md" >>"$LOG"

# ---- editing the guide ------------------------------------------------------------------------
# Move the first step down and back, draw a box and crop the second step's screenshot, split a
# step at one of its screenshots and merge it again, then export and check the picture.

order() { q "select group_concat(id) from (select id from step where run_id = $RUN order by idx)"; }
drag_on() { # drag_on <x0%> <y0%> <x1%> <y1%>: drag across the step's screenshot in the editor
  ax show Handoff AXImage "The step's screenshot" >/dev/null; sleep 0.5
  read -r ix iy iw ih <<<"$(rect_of Handoff AXImage "The step's screenshot")"
  cliclick dd:$((ix + iw * $1 / 100)),$((iy + ih * $2 / 100)) w:80 m:$((ix + iw * ($1 + $3) / 200)),$((iy + ih * ($2 + $4) / 200)) w:80 \
    m:$((ix + iw * $3 / 100)),$((iy + ih * $4 / 100)) w:80 du:$((ix + iw * $3 / 100)),$((iy + ih * $4 / 100))
  sleep 1
}
front Handoff
ax press Handoff AXRadioButton "2 Guide" >/dev/null; sleep 1
BEFORE=$(order)
ax press Handoff AXButton Edit 0 >/dev/null || die "Edit button"
sleep 0.8
ax press Handoff AXButton "Move down" >/dev/null || die "Move down"
sleep 1
AFTER=$(order)
[ "$AFTER" = "$(echo "$BEFORE" | awk -F, '{print $2","$1}')" ] && ok "editing: Move down swaps the steps" || bad "editing: Move down swaps the steps ($BEFORE -> $AFTER)"
ax press Handoff AXButton "Move up" >/dev/null || die "Move up"
sleep 1
[ "$(order)" = "$BEFORE" ] && ok "editing: Move up puts it back" || bad "editing: Move up puts it back"
ax press Handoff AXButton Done >/dev/null; sleep 0.5
ax press Handoff AXButton Edit 1 >/dev/null || die "Edit on the second step"
sleep 0.8
STEP2=$(echo "$BEFORE" | cut -d, -f2)
drag_on 20 30 60 60
ax press Handoff AXRadioButton Crop >/dev/null || die "Crop tool"
drag_on 5 5 90 90
MARKUP=$(q "select markup from step where id = $STEP2")
log "markup: $MARKUP"
check "editing: the box and the crop are kept on the step" python3 -c "
import json,sys; m=json.loads(sys.argv[1]); assert m['crop'] and m['crop']['w']>100 and len(m['shapes'])==1 and m['shapes'][0]['kind']=='box', m" "$MARKUP"
N_OWN=$(q "select count(*) from frame f, step s where s.id = $STEP2 and f.run_id = $RUN and f.deleted = 0 and f.ts > s.started_at and f.ts <= s.ended_at")
if [ "$N_OWN" -gt 0 ] && ax press Handoff AXButton "Split here" >/dev/null; then
  sleep 1
  [ "$(q "select count(*) from step where run_id = $RUN")" = 3 ] && ok "editing: Split here makes two steps of one" || bad "editing: Split here makes two steps of one"
  ax press Handoff AXButton "Merge with the next step" >/dev/null || die "Merge"
  sleep 1
  [ "$(q "select count(*) from step where run_id = $RUN")" = 2 ] && ok "editing: Merge with the next step joins them again" || bad "editing: Merge with the next step joins them again"
else
  bad "editing: the step has a second screenshot to split at ($N_OWN)"
fi
MARKUP=$(q "select markup from step where id = $STEP2")
rm -rf "$EXPORT"/*
export_guide
IMG=$(printf "%s/images/step-%02d.webp" "$OUT" 2)
dwebp -quiet "$IMG" -ppm -o "$RUNDIR/edited.ppm"
check "editing: the exported screenshot is cut to the crop and has the box" python3 -c "
import json,sys
m=json.loads(sys.argv[1]); d=open('$RUNDIR/edited.ppm','rb').read(); parts=d.split(b'\n',3); W,H=map(int,parts[1].split()); px=parts[3]
assert (W,H)==(m['crop']['w'],m['crop']['h']), ((W,H), m['crop'])
red=sum(1 for i in range(0,len(px),3) if px[i]>200 and px[i+1]<60 and px[i+2]<60)
assert red>200, red
print('size', W, H, 'red pixels', red)" "$MARKUP"

osascript -e 'tell application "Handoff" to quit' >/dev/null 2>&1
summary
[ "$FAIL" -eq 0 ]
