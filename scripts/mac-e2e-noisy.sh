#!/bin/bash
# A noisy session: the same supplier-invoice task done the way people really work, with a
# browser full of unrelated tabs, quick detours into other apps and rapid switching. Checks
# that the guide keeps the task's thread (the core actions present, in order) and that the
# noise does not swamp it. Same requirements as scripts/mac-e2e.sh; about four minutes.
#
#   scripts/mac-e2e-noisy.sh
#
# Core actions: approve invoice 1042 in the supplier portal, note it in TextEdit and save with
# Cmd+S, download the remittance. Noise: Safari tabs (news, an inbox, an expense policy, the
# weather) visited and clicked between core actions, Calculator, System Settings, Finder, and
# bursts of app switching.

set -u
cd "$(dirname "$0")/.."
ROOT=$(pwd)
E2E=$ROOT/scripts/e2e
APP=/Applications/Handoff.app
TASK="Monthly supplier invoices"
BASE=${HANDOFF_E2E_DIR:-/tmp/handoff-e2e}
RUNDIR=$BASE/noisy-$(date +%Y%m%d-%H%M%S)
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

preflight

# ---- fixtures: the task's pages and the noise around them --------------------------------------

page() { # page <file> <title> <body html>
  cat >"$WORK/$1" <<EOF
<!doctype html><html><head><meta charset="utf-8"><title>$2</title>
<style>body{font:16px -apple-system,sans-serif;margin:40px;max-width:900px}
button{font-size:18px;padding:12px 24px;margin:12px 12px 12px 0}#status{font-weight:600;margin-top:20px}
li{margin:10px 0}</style></head><body>$3</body></html>
EOF
}
page portal.html "Supplier Portal - Invoices" '<h1>Invoices awaiting approval</h1><p>Acme Ltd, invoice 1042, 1,250.00</p>
<button onclick="status.textContent=`Invoice 1042 approved`">Approve invoice 1042</button>
<button onclick="status.textContent=`Remittance downloaded`">Download remittance</button><div id="status">Waiting</div>'
page news.html "Morning Headlines" '<h1>Morning headlines</h1><ul><li><button>Rail strike called off</button></li>
<li><button>Rates held at 4.25%</button></li><li><button>Local team wins cup</button></li></ul>'
page inbox.html "Inbox (3 unread)" '<h1>Inbox</h1><ul><li>Lunch on Friday?</li><li>Your parcel is on its way</li>
<li>Team photo</li></ul><button>Mark all as read</button>'
page policy.html "Expense Policy" '<h1>Expense policy</h1><p>Claims over 500.00 need a second approver.
Receipts are kept for six years. Mileage is paid at 0.45 per mile.</p><button>Download PDF</button>'
page weather.html "Weather - London" '<h1>London</h1><p>Light rain, 12 degrees. Clearing later.</p><button>Next 7 days</button>'
printf 'Supplier invoices, October\n' >"$WORK/notes.txt"

# Safari: Cmd+<n> selects tab n. By key code: System Events types digits on the keypad, which
# Safari does not treat as tab shortcuts.
tab() {
  local codes=(0 18 19 20 21 23 22 26 28 25)
  osascript -e "tell application \"System Events\" to key code ${codes[$1]} using command down" >/dev/null
  sleep 1.2
}
click_page() { click_el Safari AXButton "$1" 0 "$1"; sleep 0.8; }

start_handoff

# Safari with the five tabs on the second display, TextEdit and Finder on the main one.
# Safari opens each file in its own window; Window > Merge All Windows makes them tabs of one.
for f in portal news inbox policy weather; do open -a Safari "$WORK/$f.html"; sleep 1.5; done
sleep 2
front Safari
osascript -e 'tell application "System Events" to tell process "Safari" to click menu item "Merge All Windows" of menu "Window" of menu bar 1' >/dev/null \
  || die "could not merge the Safari windows into tabs"
sleep 1.5
tab 1
raise_win Safari "Supplier Portal"
set_bounds Safari $((SX + 60)) $((SY + 80)) $((SX + 1160)) $((SY + 860))
open -a TextEdit "$WORK/notes.txt"; sleep 2.5
raise_win TextEdit notes
set_bounds TextEdit 640 120 1440 720
open "$WORK"; sleep 2
raise_win Finder work
set_bounds Finder 700 300 1500 800

# ---- record ------------------------------------------------------------------------------------

front Handoff
ax press Handoff AXRadioButton Record >/dev/null; sleep 1
click_at $(read -r x y w h <<<"$(rect_of Handoff AXTextField Task)"; echo $((x + w / 2)) $((y + h / 2))) "task field"
shortcut a
type_text "$TASK"
sleep 0.5
cliclick kp:esc
ax press Handoff AXButton Record >/dev/null || die "Record button"
wait_for 10 sh -c "osascript -l JavaScript '$E2E/ax.js' text Handoff | grep -q 'active time'" || die "recording did not start"
REC_T0=$(date +%s)

# Noise: news and inbox first.
raise_win Safari "Supplier Portal"; sleep 0.8
tab 2; click_page "Rail strike called off"; click_page "Rates held at 4.25%"
tab 3; click_page "Mark all as read"
# Core 1: approve the invoice.
tab 1; click_page "Approve invoice 1042"
# Noise: a quick sum in Calculator.
open -a Calculator; sleep 2
type_text "1250*0.2="; sleep 1.5
# Noise: flick through the tabs.
raise_win Safari "Supplier Portal"; sleep 0.5
for n in 4 5 2 4 1 3; do tab "$n"; done
tab 4; click_page "Download PDF"
# Core 2: note it and save.
raise_win TextEdit notes; sleep 0.6
click_el TextEdit AXTextArea "" 0 "TextEdit text" || die "TextEdit text area"
cliclick kp:arrow-down kp:end
cliclick t:" Acme 1042 approved, 1,250.00"
sleep 0.5
shortcut s; sleep 1.5
# Noise: System Settings and Finder, then a burst of switching.
open "x-apple.systempreferences:com.apple.preference.general"; sleep 3
raise_win Finder work; sleep 0.8
read -r fx fy fw fh <<<"$(window_rect Finder)"
click_at $((fx + fw / 2)) $((fy + fh / 2)) "Finder window" "$fx" "$fy" "$fw" "$fh"
for p in Safari TextEdit Calculator Finder Safari TextEdit; do front "$p"; sleep 0.4; done
# Core 3: download the remittance.
raise_win Safari "Supplier Portal"; sleep 0.5
tab 1; click_page "Download remittance"
# Noise: the weather, and the news again.
tab 5; click_page "Next 7 days"
tab 2; click_page "Local team wins cup"
sleep 2

front Handoff
ax press Handoff AXButton Stop >/dev/null || die "Stop button"
wait_for 10 rect_of Handoff AXButton "Count without reviewing" || die "recording did not stop"
RECORD_S=$(( $(date +%s) - REC_T0 ))
RUN=$(q "select id from run order by started_at desc limit 1")
ok "noisy session recorded (${RECORD_S}s)"

# ---- guide -------------------------------------------------------------------------------------

ax press Handoff AXButton Review >/dev/null || die "Review button"
sleep 2
write_guide "$RUN"
export_guide

# ---- what came out ----------------------------------------------------------------------------

FRAMES=$(q "select count(*) from frame where run_id=$RUN and deleted=0")
EVENTS=$(q "select count(*) from event where run_id=$RUN")
SWITCHES=$(q "select count(*) from event where run_id=$RUN and kind='window_change'")
CLICKN=$(q "select count(*) from event where run_id=$RUN and kind='click'")
log "captured: $FRAMES frames, $EVENTS events ($SWITCHES window changes, $CLICKN clicks)"
log "frames by window: $(q "select app || ' / ' || window_title || ': ' || count(*) from frame where run_id=$RUN and deleted=0 group by app, window_title order by min(ts)" | tr '\n' ';')"

echo "---- guide ($STEPS steps) ----" | tee -a "$LOG"
q "select (idx + 1) || '. [' || app || '] ' || title || case when coalesce(keep, 1 - detour) = 0 then '   (left out: looks like a detour)' else '' end || char(10) || '     ' || description from step where run_id=$RUN order by idx" | tee -a "$LOG"
echo "---- summary ----" | tee -a "$LOG"
q "select coalesce(summary, '(none)') from run where id=$RUN" | tee -a "$LOG"

# Where each core action landed: the first step whose words mention it.
# Steps that go into the guide: not left out as detours.
INCLUDED="run_id=$RUN and coalesce(keep, 1 - detour) = 1"
step_of() { # step_of <sql LIKE pattern>...: index of the first included step mentioning it
  local where=""
  for p in "$@"; do where="$where or lower(title || ' ' || description) like lower('$p')"; done
  q "select min(idx) + 1 from step where $INCLUDED and (0 $where)"
}
APPROVE=$(step_of '%approve%' '%1042%')
SAVE=$(step_of '%save%' '%cmd+s%')
REMIT=$(step_of '%remittance%')
log "core actions at steps: approve=$APPROVE save=$SAVE remittance=$REMIT"
[ -n "$APPROVE" ] && ok "core: approving invoice 1042 is a step ($APPROVE)" || bad "core: approving invoice 1042 is a step"
[ -n "$SAVE" ] && ok "core: saving the notes is a step ($SAVE)" || bad "core: saving the notes is a step"
[ -n "$REMIT" ] && ok "core: downloading the remittance is a step ($REMIT)" || bad "core: downloading the remittance is a step"
if [ -n "$APPROVE" ] && [ -n "$SAVE" ] && [ -n "$REMIT" ] && [ "$APPROVE" -le "$SAVE" ] && [ "$SAVE" -le "$REMIT" ]; then
  ok "core: in the order they were done"
else
  bad "core: in the order they were done"
fi

# Clear noise: unrelated to supplier invoices by any reading. The inbox, the expense policy,
# Calculator and Finder are ambiguous (invoices arrive by mail, the policy governs approval, the
# sum may be VAT, the folder holds the notes): reported, not judged.
CLEAR="(app = 'System Settings' or lower(title || description) like '%headline%' or lower(title || description) like '%weather%' or lower(title || description) like '%news%' or lower(title || description) like '%local team%' or lower(title || description) like '%rail strike%')"
AMBIGUOUS="(app in ('Calculator','Finder') or lower(title || description) like '%inbox%' or lower(title || description) like '%policy%')"
GUIDE_STEPS=$(q "select count(*) from step where $INCLUDED")
DETOURS=$(q "select count(*) from step where run_id=$RUN and detour=1")
CLEAR_IN=$(q "select count(*) from step where $INCLUDED and $CLEAR")
AMBIG_IN=$(q "select count(*) from step where $INCLUDED and $AMBIGUOUS and not $CLEAR")
log "guide: $GUIDE_STEPS steps in the guide, $DETOURS flagged as detours, $CLEAR_IN clear-noise and $AMBIG_IN ambiguous steps left in"
log "left out: $(q "select (idx + 1) || '. [' || app || '] ' || title from step where run_id=$RUN and coalesce(keep, 1 - detour) = 0 order by idx" | tr '\n' '|')"
[ "$DETOURS" -ge 3 ] && ok "focus: detours flagged ($DETOURS)" || bad "focus: detours flagged ($DETOURS, want at least 3)"
[ "$CLEAR_IN" -eq 0 ] && ok "focus: no clear noise (news, weather, settings) left in the guide" || bad "focus: clear noise left in the guide ($CLEAR_IN steps)"
[ "$GUIDE_STEPS" -le 8 ] && ok "focus: $GUIDE_STEPS steps in the guide for a 3-action task (limit 8)" || bad "focus: $GUIDE_STEPS steps in the guide (limit 8)"
SUMMARY=$(q "select lower(coalesce(summary, '')) from run where id=$RUN")
echo "$SUMMARY" | grep -qE "weather|headline|news" && bad "focus: the summary mentions the detours" || ok "focus: the summary leaves the detours out"

# ---- clean up -----------------------------------------------------------------------------------

raise_win Safari "Supplier Portal" && osascript -e 'tell application "System Events" to keystroke "w" using {command down, shift down}' >/dev/null
sleep 0.8
close_win TextEdit notes
close_win Finder work
front Calculator && shortcut q
osascript -e 'tell application "Handoff" to quit' >/dev/null 2>&1

summary
[ "$FAIL" -eq 0 ]
