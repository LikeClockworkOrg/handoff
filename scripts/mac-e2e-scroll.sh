#!/bin/bash
# End-to-end test of scrolling on macOS, on a fresh data folder.
#
#   scripts/mac-e2e-scroll.sh
#
# Needs what scripts/mac-e2e.sh needs. About three minutes.
#
# Records a long Safari page: a click at the top, a scroll down past a screenful, and a click on
# a button that was below the fold. Checks the scroll is kept as one movement down, that the
# guide says "Scroll down to “Confirm payment”", and that playbook.json gives the step's scroll.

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

cat >"$WORK/payment.html" <<'HTML'
<!doctype html><html><head><meta charset="utf-8"><title>Supplier payment</title><style>
body{font:20px -apple-system,sans-serif;margin:60px;color:#1d1d1f}button{font:inherit;padding:10px 22px}
.filler{height:2600px;border-left:4px solid #e5e5ea;padding-left:16px;color:#6e6e73}</style></head>
<body><h1>Acme Ltd: payment run</h1><button onclick="this.textContent='Opened'">Open the payment</button>
<div class="filler"><p>Invoice lines</p><p>Line 1: consulting</p><p>Line 2: travel</p></div>
<h2>Payment details</h2><p>Amount: 1,250.00</p>
<button onclick="this.textContent='Confirmed'">Confirm payment</button></body></html>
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

osascript -e 'tell application "Handoff" to quit' >/dev/null 2>&1
summary
[ "$FAIL" -eq 0 ]
