#!/bin/bash
# End-to-end test of Handoff's menu bar on macOS, on a fresh data folder, with no human.
#
#   scripts/mac-e2e-menubar.sh
#
# Needs what scripts/mac-e2e.sh needs. About two minutes; keep hands off the Mac.
#
# 1. records a short task through the window, so the menu has a recent task;
# 2. starts it again from the menu bar (Record "…") and checks a run is recording and the menu
#    says so;
# 3. opens the note window with Control-Option-N (clicking in it first, as it asks, when macOS
#    withheld the hot key), types a note, saves it with Cmd-Return, and checks the note is stored
#    on the run and the recording carries on;
# 4. pauses and resumes from the menu and checks the pause is recorded;
# 5. stops with Stop and review and checks the run is closed, the window shows its review, and
#    none of the clicks on Handoff's menu were recorded as part of the task.

set -u
cd "$(dirname "$0")/.."
ROOT=$(pwd)
E2E=$ROOT/scripts/e2e
APP=/Applications/Handoff.app
TASK="Weekly bank reconciliation"
NOTE="Match each statement line to a ledger entry before closing the week"
BASE=${HANDOFF_E2E_DIR:-/tmp/handoff-e2e}
RUNDIR=$BASE/menubar-$(date +%Y%m%d-%H%M%S)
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
preflight
clang -O2 -framework ApplicationServices -o "$BIN/hidkey" "$E2E/hidkey.c" || die "building the key helper"

# The menu bar item is the app's second menu bar in System Events. Its menu opens on a real
# click only (an accessibility press does not reach the tray's click handler).
menu_open() {
  local x y w h
  IFS=, read -r x y w h <<<"$(osascript -e 'tell application "System Events" to tell process "Handoff" to get {position, size} of menu bar item 1 of menu bar 2' | tr -d ' ')"
  cliclick "c:$((x + w / 2)),$((y + h / 2))"
  sleep 0.6
}
menu_items() { # the menu is rebuilt when the recording changes: read again if it came back empty
  local items=""
  for _ in 1 2 3; do
    menu_open
    items=$(osascript -e 'tell application "System Events" to tell process "Handoff" to get name of every menu item of menu 1 of menu bar item 1 of menu bar 2' 2>>"$LOG")
    cliclick kp:esc
    [ -n "$items" ] && break
    sleep 1
  done
  echo "$items"
}
menu_click() { # menu_click <item name>
  menu_open
  osascript -e "tell application \"System Events\" to tell process \"Handoff\" to click menu item \"$1\" of menu 1 of menu bar item 1 of menu bar 2" >>"$LOG" 2>&1
}
latest_run() { q "select id from run order by started_at desc limit 1"; }

# ---- 1. a task recorded once through the window -----------------------------------------------

start_handoff
front Handoff
ax press Handoff AXRadioButton Record >/dev/null; sleep 1
click_at $(read -r x y w h <<<"$(rect_of Handoff AXTextField Task)"; echo $((x + w / 2)) $((y + h / 2))) "task field"
type_text "$TASK"
cliclick kp:esc
ax press Handoff AXButton Record >/dev/null || die "1. Record button"
wait_for 10 sh -c "osascript -l JavaScript '$E2E/ax.js' text Handoff | grep -q 'active time'" || die "1. recording did not start"
open -a Finder "$WORK"; sleep 2
front Handoff
ax press Handoff AXButton Stop >/dev/null || die "1. Stop"
wait_for 10 rect_of Handoff AXButton "Count without reviewing" || die "1. finished screen"
ax press Handoff AXButton "Count without reviewing" >/dev/null
sleep 1
FIRST=$(latest_run)
ok "1. recorded '$TASK' once through the window (run $FIRST)"

# ---- 2. Record from the menu bar --------------------------------------------------------------

ITEMS=$(menu_items)
log "menu: $ITEMS"
case "$ITEMS" in *"Record “${TASK}”"*) ok "2. the menu offers Record “${TASK}”" ;; *) die "2. the menu offers the recent task (got: $ITEMS)" ;; esac
raise_win Finder work   # recording starts with the work in front, not Handoff
menu_click "Record “${TASK}”"
sleep 2
RUN=$(latest_run)
[ "$RUN" != "$FIRST" ] && [ "$(q "select ended_at is null from run where id=$RUN")" = 1 ] \
  && ok "2. a new run is recording (run $RUN)" || die "2. a new run is recording"
ITEMS=$(menu_items)
sleep 0.8
[ "$(frontmost)" = Finder ] && ok "2. after the menu, the app in front is the one the person was using" \
  || bad "2. after the menu, the app in front is the one the person was using (got $(frontmost))"
case "$ITEMS" in *"Recording: ${TASK}"*"Add a note…"*"Pause"*"Stop and review"*) ok "2. the menu shows the recording: $(echo "$ITEMS" | cut -c1-80)" ;; *) bad "2. the menu shows the recording (got: $ITEMS)" ;; esac

# ---- 3. a note from anywhere ------------------------------------------------------------------

front Finder
# As a keyboard sends it (key code 45 is N). After the menu bar menu has been open, macOS
# withholds the hot key and Handoff catches the press in its input tap instead; the window then
# shows but gets the keyboard only after a click, and says so (src-tauri/src/shortcut.rs).
"$BIN/hidkey" 45 co
wait_for 10 sh -c "osascript -e 'tell application \"System Events\" to tell process \"Handoff\" to count (windows whose name is \"Note\")' | grep -q 1" \
  && ok "3. Control-Option-N opened the note window" || die "3. note window"
sleep 1
note_texts() { osascript -l JavaScript -e 'const w=Application("System Events").processes.byName("Handoff").windows.byName("Note"); const out=[]; const walk=(e,d)=>{ if(d>14) return; let k=[]; try{k=e.uiElements()}catch(_){}; for(const c of k){ try{ if(c.role()==="AXStaticText") out.push(c.value()) }catch(_){}; walk(c,d+1);} }; walk(w,0); out.join("|")'; }
note_box() { osascript -l JavaScript -e 'const w=Application("System Events").processes.byName("Handoff").windows.byName("Note"); let hit=""; const walk=(e,d)=>{ if(d>14||hit) return; let k=[]; try{k=e.uiElements()}catch(_){}; for(const c of k){ try{ if(c.role()==="AXTextArea"){ const [x,y]=c.position(), [w2,h]=c.size(); hit=Math.round(x+w2/2)+","+Math.round(y+h/2); return; } }catch(_){}; walk(c,d+1);} }; walk(w,0); hit'; }
if grep -q 'hot key missed' "$DATA/logs/handoff.log"; then
  note_texts | grep -q "Click in the box to type" && ok "3. the hot key was withheld; the window asks for a click" || bad "3. the window asks for a click when the hot key was withheld"
  cliclick "c:$(note_box)"   # what the person does
  sleep 0.5
else
  ok "3. the hot key arrived"
fi
wait_for 8 sh -c "osascript -e 'tell application \"System Events\" to tell process \"Handoff\" to get role of (value of attribute \"AXFocusedUIElement\")' | grep -q AXTextArea" \
  && ok "3. the note's box has the cursor" || bad "3. the note's box has the cursor"
type_text "$NOTE"
osascript -e 'tell application "System Events" to keystroke return using command down'
sleep 1.5
[ "$(q "select count(*) from note where run_id=$RUN and text='$NOTE'")" = 1 ] \
  && ok "3. the note is saved on the run" || bad "3. the note is saved on the run"
[ "$(osascript -e 'tell application "System Events" to tell process "Handoff" to count (windows whose name is "Note")')" = 0 ] \
  && ok "3. the note window closed after saving" || bad "3. the note window closed after saving"
sleep 0.5
[ "$(frontmost)" = Finder ] && ok "3. after the note, back in the app the person was using" \
  || bad "3. after the note, back in the app the person was using (got $(frontmost))"
[ "$(q "select ended_at is null from run where id=$RUN")" = 1 ] \
  && ok "3. still recording after the note" || die "3. still recording after the note"

# ---- 4. pause and resume ----------------------------------------------------------------------

menu_click "Pause"
sleep 1.5
ITEMS=$(menu_items)
case "$ITEMS" in *"Paused: ${TASK}"*"Resume"*) ok "4. paused from the menu" ;; *) bad "4. paused from the menu (got: $ITEMS)" ;; esac
menu_click "Resume"
sleep 1
[ "$(q "select count(*) from pause where run_id=$RUN and reason='user' and ended_at is not null")" -ge 1 ] \
  && ok "4. resumed; the pause is recorded" || bad "4. resumed; the pause is recorded ($(q "select group_concat(reason) from pause where run_id=$RUN"))"

# ---- 5. Stop and review -----------------------------------------------------------------------

menu_click "Stop and review"
sleep 2.5
[ "$(q "select ended_at is not null from run where id=$RUN")" = 1 ] && ok "5. Stop and review closed the run" || bad "5. Stop and review closed the run"
rect_of Handoff AXRadioButton "1 Check" >/dev/null && ok "5. the window shows the run's review" || bad "5. the window shows the run's review"
ITEMS=$(menu_items)
case "$ITEMS" in *"Record “${TASK}”"*) ok "5. the menu is back to idle" ;; *) bad "5. the menu is back to idle (got: $ITEMS)" ;; esac

# The menu clicks were on Handoff, not part of the task: none may be in the run.
[ "$(q "select count(*) from event where run_id=$RUN and kind='click'")" = 0 ] \
  && ok "5. no clicks on Handoff's menu were recorded" \
  || bad "5. no clicks on Handoff's menu were recorded ($(q "select group_concat(x || ',' || y || ' ' || app, '; ') from event where run_id=$RUN and kind='click'"))"

close_win Finder work
osascript -e 'tell application "Handoff" to quit' >/dev/null 2>&1
log "Handoff quit; reopen it normally to return to your own library"
summary
[ "$FAIL" -eq 0 ]
