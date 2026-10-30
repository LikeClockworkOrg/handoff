#!/bin/bash
# End-to-end test of the password-field pause on macOS, on a fresh data folder.
#
#   scripts/mac-e2e-password.sh
#
# Needs what scripts/mac-e2e.sh needs. About two minutes; keep hands off the Mac.
#
# With "Record what I type" on, records a sign-in in Safari: a user name, then a password, then
# Sign in. Nothing typed into the password field may be kept: not counted, not as text. The
# sign-in itself stays a step: the click on Sign in is recorded and the recording never pauses.

set -u
cd "$(dirname "$0")/.."
ROOT=$(pwd)
E2E=$ROOT/scripts/e2e
APP=/Applications/Handoff.app
TASK="Sign in to the supplier portal"
BASE=${HANDOFF_E2E_DIR:-/tmp/handoff-e2e}
RUNDIR=$BASE/password-$(date +%Y%m%d-%H%M%S)
DATA=$RUNDIR/data
WORK=$RUNDIR/work
BIN=$RUNDIR/bin
CLICKS=$RUNDIR/clicks.jsonl
DISPLAYS=$RUNDIR/displays.json
LOG=$RUNDIR/e2e.log
DB=$DATA/handoff.db
mkdir -p "$DATA" "$WORK" "$BIN"
: >"$CLICKS"
source "$E2E/lib.sh"
trap close_test_tabs EXIT
preflight

cat >"$WORK/signin.html" <<'EOF'
<!doctype html><html><head><meta charset="utf-8"><title>Supplier Portal - Sign in</title><style>
body{font:19px -apple-system,sans-serif;margin:60px}input{font:inherit;display:block;margin:10px 0 18px;padding:9px 12px;width:320px}
button{font:inherit;padding:10px 22px}</style></head><body><h1>Sign in</h1>
<label>User name <input id="user" aria-label="User name"></label>
<label>Password <input id="pass" type="password" aria-label="Password"></label>
<button onclick="document.title='Supplier Portal - Invoices'">Sign in</button></body></html>
EOF

start_handoff
ax press Handoff AXCheckBox "Record what I type" >/dev/null || die "Record what I type"
sleep 1
[ "$(q "select value from setting where key='capture_typed_text'")" = true ] && ok "typed text recording is on" || die "typed text recording is on"
front Handoff
ax press Handoff AXRadioButton Record >/dev/null; sleep 1
click_at $(read -r x y w h <<<"$(rect_of Handoff AXTextField Task)"; echo $((x + w / 2)) $((y + h / 2))) "task field"
type_text "$TASK"
cliclick kp:esc
ax press Handoff AXButton Record >/dev/null || die "Record button"
wait_for 10 sh -c "osascript -l JavaScript '$E2E/ax.js' text Handoff | grep -q 'active time'" || die "recording did not start"

open -a Safari "$WORK/signin.html"; sleep 3
raise_win Safari "Supplier Portal"
set_bounds Safari 60 80 1000 700
sleep 1
click_el Safari AXTextField "User name" || die "user name field"
type_text "jdoe"            # 4 keys, counted
sleep 1.5
click_el Safari AXTextField "Password" 2>/dev/null || click_el Safari AXSecureTextField "Password" || die "password field"
sleep 0.2
type_text "hunter2secret"   # 13 keys, must not be counted
sleep 3                     # a heartbeat would take a screenshot now, unless paused
PW_FROM=$(python3 -c 'import time; print(int(time.time()*1000))')
click_el Safari AXButton "Sign in" || die "sign in"
sleep 3
front Handoff
ax press Handoff AXButton Stop >/dev/null || die "Stop"
wait_for 10 rect_of Handoff AXButton "Review" || die "finished screen"

RUN=$(q "select id from run order by started_at desc limit 1")
KEYS=$(q "select ifnull(sum(json_extract(payload, '$.count')), 0) from event where run_id=$RUN and kind in ('keycount', 'typed')")
TYPED=$(q "select group_concat(json_extract(payload, '$.text'), '|') from event where run_id=$RUN and kind='typed'")
log "keys kept: $KEYS; typed text: $TYPED"
[ "$KEYS" -le 5 ] && ok "no key typed into the password field was kept ($KEYS keys in all, 4 in the user name)" \
  || bad "no key typed into the password field was kept ($KEYS keys in all)"
case "$TYPED" in *hunter*|*secret*|*2s*) bad "the password is not in the typed text ($TYPED)" ;; *) ok "the password is not in the typed text" ;; esac
case "$TYPED" in *jdoe*) ok "the user name was kept as typed (typed text is on)" ;; *) bad "the user name was kept as typed ($TYPED)" ;; esac
[ "$(q "select count(*) from pause where run_id=$RUN")" = 0 ] && ok "the recording did not pause" || bad "the recording did not pause"
[ "$(q "select count(*) from event where run_id=$RUN and kind='click' and ts > $PW_FROM")" -ge 1 ] \
  && ok "the Sign in click is a step" || bad "the Sign in click is a step"

close_test_tabs
osascript -e 'tell application "Handoff" to quit' >/dev/null 2>&1
summary
[ "$FAIL" -eq 0 ]
