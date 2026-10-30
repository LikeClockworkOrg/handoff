#!/bin/bash
# End-to-end test of following a guide on macOS, on a fresh data folder.
#
#   scripts/mac-e2e-follow.sh
#
# Needs what scripts/mac-e2e.sh needs. About five minutes.
#
# Records a three-step task in Safari (open a supplier from a list, approve it, send the
# confirmation), writes and exports the guide, and follows it: the follow window opens on step 1,
# Next and Back move through it and hand the focus back to Safari, and with "Move on by itself"
# on, doing the steps in Safari turns the pages. Closing the window stops it.

set -u
cd "$(dirname "$0")/.."
ROOT=$(pwd)
E2E=$ROOT/scripts/e2e
APP=/Applications/Handoff.app
TASK="Approve a new supplier"
BASE=${HANDOFF_E2E_DIR:-/tmp/handoff-e2e}
RUNDIR=$BASE/follow-$(date +%Y%m%d-%H%M%S)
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

# Two pages: the supplier list, and the supplier, with its title in the window.
cat >"$WORK/suppliers.html" <<'HTML'
<!doctype html><html><head><meta charset="utf-8"><title>Suppliers</title><style>
body{font:20px -apple-system,sans-serif;margin:60px;color:#1d1d1f}button{font:inherit;padding:10px 22px}</style></head>
<body><h1>New suppliers</h1><p>Acme Ltd, waiting for approval</p>
<button onclick="location.href='acme.html'">Open Acme</button></body></html>
HTML
cat >"$WORK/acme.html" <<'HTML'
<!doctype html><html><head><meta charset="utf-8"><title>Acme Ltd – Supplier</title><style>
body{font:20px -apple-system,sans-serif;margin:60px;color:#1d1d1f}button{font:inherit;padding:10px 22px;margin-right:12px}</style></head>
<body><h1>Acme Ltd</h1><p>Bank details checked.</p>
<button onclick="st.textContent='Approved'">Approve supplier</button>
<button onclick="st.textContent='Sent'">Send confirmation</button> <span id="st"></span></body></html>
HTML

follow_text() { AX_WIN="Follow the guide" osascript -l JavaScript "$E2E/ax.js" text Handoff 2>/dev/null; }
follow_press() { AX_WIN="Follow the guide" osascript -l JavaScript "$E2E/ax.js" press Handoff "$@" >/dev/null; }
step_of() { follow_text | grep -oE '^Step [0-9]+ of [0-9]+' | head -n 1; }

start_handoff
front Handoff
ax press Handoff AXRadioButton Record >/dev/null; sleep 1
click_at $(read -r x y w h <<<"$(rect_of Handoff AXTextField Task)"; echo $((x + w / 2)) $((y + h / 2))) "task field"
type_text "$TASK"
cliclick kp:esc
ax press Handoff AXButton Record >/dev/null || die "Record button"
wait_for 10 sh -c "osascript -l JavaScript '$E2E/ax.js' text Handoff | grep -q 'active time'" || die "recording did not start"
open -a Safari "$WORK/suppliers.html"; sleep 3
raise_win Safari "Suppliers"
set_bounds Safari 60 80 1100 760
sleep 1.5
click_el Safari AXButton "Open Acme" || die "Open Acme"
sleep 9
click_el Safari AXButton "Approve supplier" || die "Approve supplier"
sleep 9
click_el Safari AXButton "Send confirmation" || die "Send confirmation"
sleep 3
front Handoff
ax press Handoff AXButton Stop >/dev/null || die "Stop"
wait_for 10 rect_of Handoff AXButton "Review" || die "finished screen"
ax press Handoff AXButton Review >/dev/null || die "Review"
sleep 2
RUN=$(q "select id from run order by started_at desc limit 1")
write_guide "$RUN"
export_guide
STEPS=$(python3 -c "import json; print(len(json.load(open('$OUT/playbook.json'))['steps']))")
log "exported $STEPS steps; targets: $(python3 -c "import json; print([[c['target']['label'] for c in s['clicks'] if c.get('target')] for s in json.load(open('$OUT/playbook.json'))['steps']])")"
[ "$STEPS" -ge 2 ] && ok "a guide of $STEPS steps to follow" || die "a guide of at least two steps to follow ($STEPS)"

# ---- following ------------------------------------------------------------------------------

ax press Handoff AXButton "Follow this guide" >/dev/null || die "Follow this guide"
wait_for 10 sh -c "osascript -e 'tell application \"System Events\" to get name of windows of process \"Handoff\"' | grep -q 'Follow the guide'" \
  && ok "the follow window opens" || die "the follow window opens"
sleep 1.5
[ "$(step_of)" = "Step 1 of $STEPS" ] && ok "it starts at step 1" || bad "it starts at step 1 ($(step_of))"
follow_press AXButton Next; sleep 1
[ "$(step_of)" = "Step 2 of $STEPS" ] && ok "Next goes to step 2" || bad "Next goes to step 2 ($(step_of))"
[ "$(frontmost)" = "Safari" ] && ok "after Next the step's app, Safari, is in front" || bad "after Next the step's app, Safari, is in front ($(frontmost))"
follow_press AXButton Back; sleep 1
[ "$(step_of)" = "Step 1 of $STEPS" ] && ok "Back goes to step 1" || bad "Back goes to step 1 ($(step_of))"

# Move on by itself: do the task again in Safari, from the list, in a fresh window.
close_test_tabs
follow_press AXCheckBox "Move on by itself" || die "Move on by itself"
sleep 1
follow_text | grep -q "keeps none of it" && ok "it says what it watches and that it keeps nothing" || bad "it says what it watches and that it keeps nothing"
open -a Safari "$WORK/suppliers.html"; sleep 3
raise_win Safari "Suppliers"
set_bounds Safari 60 80 1100 760
sleep 1
click_el Safari AXButton "Open Acme" || die "Open Acme again"
sleep 2.5
AFTER_OPEN=$(step_of)
click_el Safari AXButton "Approve supplier" || die "Approve again"
sleep 2
click_el Safari AXButton "Send confirmation" || die "Send again"
sleep 2
AFTER_ALL=$(step_of)
log "moving on by itself: after Open Acme $AFTER_OPEN, at the end $AFTER_ALL"
[ "$AFTER_ALL" = "Step $STEPS of $STEPS" ] && ok "doing the steps in Safari turns the pages to the last one" \
  || bad "doing the steps in Safari turns the pages to the last one ($AFTER_ALL)"
grep -q "following: moved on by itself" "$DATA"/logs/*.log && ok "the log says it moved on by itself" || bad "the log says it moved on by itself"

follow_press AXButton Done || follow_press AXButton Close
sleep 1.5
osascript -e 'tell application "System Events" to get name of windows of process "Handoff"' | grep -q 'Follow the guide' \
  && bad "the follow window closes" || ok "the follow window closes"

osascript -e 'tell application "Handoff" to quit' >/dev/null 2>&1
summary
[ "$FAIL" -eq 0 ]
