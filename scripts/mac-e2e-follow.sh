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
# on, doing the steps in Safari turns the pages. Then records while following, with a step added
# and one left out, and checks the guide's check reports both and saves a report for its author.
# Closing the window stops it. Last, sets the export folder as the shared library and checks the
# Library lists the guide, search finds it, and a result opens it to follow.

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
# Click something in Safari that leads to another page, and wait for that page (its <role>
# <name>); once more if the first click did not take (a click into a window that was not in
# front only brings it forward).
click_to() { # click_to <role> <name> <then role> <then name>
  front Safari
  click_el Safari "$1" "$2" || return 1
  wait_for 8 rect_of Safari "$3" "$4" && return 0
  front Safari
  click_el Safari "$1" "$2" && wait_for 8 rect_of Safari "$3" "$4"
}
open_acme() { click_to AXButton "Open Acme" AXButton "Approve supplier"; }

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
open_acme || die "Open Acme"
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
GUIDE_STEPS=$STEPS   # write_guide sets STEPS again for the follower's recording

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
open_acme || die "Open Acme again"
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

# ---- record while following: the guide's check ------------------------------------------------
# Do a step the guide does not have (connect to the VPN), then the guide without its last step.

cat >"$WORK/vpn.html" <<'HTML'
<!doctype html><html><head><meta charset="utf-8"><title>Company VPN</title><style>
body{font:20px -apple-system,sans-serif;margin:60px;color:#1d1d1f}button{font:inherit;padding:10px 22px}</style></head>
<body><h1>Company VPN</h1><button onclick="st.textContent='Connected'">Connect</button> <span id="st"></span>
<p><a href="suppliers.html">Supplier list</a></p></body></html>
HTML
close_test_tabs
follow_press AXButton "Record while I follow" || die "Record while I follow"
wait_for 10 sh -c "[ \$(sqlite3 'file:$DB?mode=ro' 'select count(*) from run_follow') = 1 ]" \
  && ok "check: recording while following, marked as a check of the guide" || die "check: recording while following"
open -a Safari "$WORK/vpn.html"; sleep 3
raise_win Safari "Company VPN"
set_bounds Safari 60 80 1100 760
sleep 1
click_el Safari AXButton "Connect" || die "Connect"
sleep 9
# On to the supplier list in the same tab, so there is one Safari window to click in.
click_to AXLink "Supplier list" AXButton "Open Acme" || die "Supplier list"
open_acme || die "Open Acme, checking"
sleep 9
click_el Safari AXButton "Approve supplier" || die "Approve, checking"
sleep 3
follow_press AXButton Stop || die "Stop in the follow window"
RUN2=$(q "select run_id from run_follow")
# Stopping there opens the new recording's Review in the main window.
wait_for 15 sh -c "osascript -l JavaScript '$E2E/ax.js' text Handoff | grep -qiE 'not counted yet|not counting this run yet'" \
  && ok "check: Stop in the follow window opens the recording's Review" || die "check: Stop opens the recording's Review"
sleep 1
write_guide "$RUN2"
ax press Handoff AXRadioButton "3 Export" >/dev/null; sleep 2
CHECK=$(handoff_text)
echo "$CHECK" | grep -E "^(Not done|Added|Slow):" >>"$LOG"
echo "$CHECK" | grep -q "Checking the guide" && ok "check: Review shows the guide's check" || bad "check: Review shows the guide's check"
echo "$CHECK" | grep -qE "^Not done:" && ok "check: the step left out is reported as not done" || bad "check: the step left out is reported as not done"
echo "$CHECK" | grep -qE "^Added:" && ok "check: the step the guide lacks is reported as added" || bad "check: the step the guide lacks is reported as added"
REPORT=$RUNDIR/report
mkdir -p "$REPORT"
ax press Handoff AXButton "Save the report…" >/dev/null || die "Save the report"
sleep 2
front Handoff
choose_folder "$REPORT"
wait_for 15 sh -c "ls '$REPORT'/check-*.pdf" || die "the report"
grep -q "Steps not done when following it" "$REPORT"/check-*.md && grep -q "Steps done that the guide does not have" "$REPORT"/check-*.md \
  && ok "check: the report for the author says what was not done and what was added" || bad "check: the report says what was not done and what was added"
# Closed with the window's close button, as a person would part-way through.
osascript -e 'tell application "System Events" to tell process "Handoff" to click (first button of window "Follow the guide" whose subrole is "AXCloseButton")' >/dev/null
sleep 1.5
osascript -e 'tell application "System Events" to get name of windows of process "Handoff"' | grep -q 'Follow the guide' \
  && bad "the follow window closes" || ok "the follow window closes"

# ---- the shared library -----------------------------------------------------------------------
# Point Handoff at the folder the guide was exported to, as at a team's synced folder: the guide
# shows in the Library, search finds it, and a result opens it to follow.

front Handoff
ax press Handoff AXRadioButton Settings >/dev/null; sleep 1.5
ax show Handoff AXButton "Choose the folder…" >/dev/null
ax press Handoff AXButton "Choose the folder…" >/dev/null || die "Shared library: Choose the folder"
sleep 2
choose_folder "$EXPORT"
sleep 1
# The dialog gives the folder's real path (/private/tmp for /tmp).
[ "$(cd "$(q "select value from setting where key = 'shared_library'")" 2>/dev/null && pwd -P)" = "$(cd "$EXPORT" && pwd -P)" ] \
  && ok "shared: the folder is kept" || bad "shared: the folder is kept ($(q "select value from setting where key = 'shared_library'"))"
ax press Handoff AXRadioButton Library >/dev/null; sleep 2
handoff_text | grep -q "Shared library" && handoff_text | grep -q "guide, $GUIDE_STEPS steps" \
  && ok "shared: the Library lists the exported guide" || bad "shared: the Library lists the exported guide"
click_at $(read -r x y w h <<<"$(rect_of Handoff AXTextField Search)"; echo $((x + w / 2)) $((y + h / 2))) "search field"
type_text "Acme"
sleep 2
ax list Handoff 16 2>/dev/null | grep -q '"Shared"' && ok "shared: search finds the shared guide's steps" || bad "shared: search finds the shared guide's steps"
SHARED_HIT=$(ax list Handoff 16 2>/dev/null | grep AXButton | grep -oE '\[".{0,40}· step [0-9]+' | tail -n 1 | sed 's/^\["//')
log "shared result: $SHARED_HIT"
ax press Handoff AXButton "$SHARED_HIT" >/dev/null || die "shared result"
wait_for 10 sh -c "osascript -e 'tell application \"System Events\" to get name of windows of process \"Handoff\"' | grep -q 'Follow the guide'" \
  && ok "shared: a result opens the guide to follow" || bad "shared: a result opens the guide to follow"

osascript -e 'tell application "Handoff" to quit' >/dev/null 2>&1
summary
[ "$FAIL" -eq 0 ]
