#!/bin/bash
# A cohort of shorter scenarios on top of scripts/mac-e2e.sh, each driven through the UI with
# synthetic input and checked against the database and the exports. Same requirements as
# mac-e2e.sh; about fifteen minutes. One fresh data folder for all of them.
#
#   scripts/mac-e2e-scenarios.sh            all scenarios
#   scripts/mac-e2e-scenarios.sh B D        just those
#
#   A  files and a report: new folder (Cmd+Shift+N), rename, a report typed and saved
#   B  keyboard-heavy editing: Cmd+A, Cmd+C, Cmd+V, Cmd+Z, Cmd+S labelled and counted
#   C  the same task four times: "usually takes ... 4 runs" with its middle range
#   D  an app excluded from the Settings suggestions: Calculator never captured
#   E  typed-text capture: kept on this computer, redacted in every export
#   F  review clean-up: remove an app, leave out a title, delete a recording

set -u
cd "$(dirname "$0")/.."
ROOT=$(pwd)
E2E=$ROOT/scripts/e2e
APP=/Applications/Handoff.app
BASE=${HANDOFF_E2E_DIR:-/tmp/handoff-e2e}
RUNDIR=$BASE/scenarios-$(date +%Y%m%d-%H%M%S)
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
ONLY="${*:-A B C D E F}"

source "$E2E/lib.sh"

preflight
start_handoff

want() { case " $ONLY " in *" $1 "*) return 0 ;; esac; return 1; }

# ---- helpers ------------------------------------------------------------------------------------

begin() { # begin <task name>: start recording from the Record tab. Never types blind: a
  # keystroke landing on a focused button would press it.
  local task=$1 try
  for try in 1 2 3; do
    front Handoff
    ax press Handoff AXRadioButton Record >/dev/null 2>&1
    wait_for 8 rect_of Handoff AXTextField Task && break
    log "begin: Record tab not ready (try $try)"
    cliclick kp:esc; sleep 2
  done
  rect_of Handoff AXTextField Task >/dev/null || { "$BIN/shot" "$RUNDIR/begin-failed-$(date +%s).png" 0 >/dev/null; return 1; }
  click_at $(read -r x y w h <<<"$(rect_of Handoff AXTextField Task)"; echo $((x + w / 2)) $((y + h / 2))) "task field"
  shortcut a
  type_text "$task"
  sleep 0.4
  cliclick kp:esc
  if ! ax list Handoff 12 | grep -q "AXTextField \[\"Task\",\"$task\""; then
    log "begin: the task field does not hold '$task'"
    "$BIN/shot" "$RUNDIR/begin-failed-$(date +%s).png" 0 >/dev/null
    return 1
  fi
  ax press Handoff AXButton Record >/dev/null || return 1
  wait_for 10 sh -c "osascript -l JavaScript '$E2E/ax.js' text Handoff | grep -q 'active time'"
}

finish() { # finish count|review: stop, then count it or open Review
  front Handoff
  ax press Handoff AXButton Stop >/dev/null || return 1
  wait_for 10 rect_of Handoff AXButton "Count without reviewing" || return 1
  if [ "$1" = count ]; then
    ax press Handoff AXButton "Count without reviewing" >/dev/null
  else
    ax press Handoff AXButton Review >/dev/null
  fi
  sleep 1.5
}

last_run() { q "select id from run order by id desc limit 1"; }

edit_file() { # edit_file <path>: open in TextEdit, front, placed, cursor at the end
  open -a TextEdit "$1"; sleep 2.5
  raise_win TextEdit "$(basename "$1")"
  set_bounds TextEdit 640 120 1440 720
  click_el TextEdit AXTextArea "" 0 "TextEdit text" >/dev/null
  shortcut_key 125   # Cmd+Down: end of document
}

shortcut_key() { osascript -e "tell application \"System Events\" to key code $1 using command down" >/dev/null; sleep 0.3; }
press_return() { osascript -e 'tell application "System Events" to key code 36' >/dev/null; sleep 0.4; }

confirm_click() { # confirm_click <role> <label> [n]: arm and confirm by two real clicks on the
  # same spot (finding the armed button by its new label takes longer than it stays armed)
  local r x y w h
  r=$(rect_of Handoff "$1" "$2" "${3:-0}") || return 1
  read -r x y w h <<<"$r"
  front Handoff
  cliclick "c:$((x + w / 2)),$((y + h / 2))"
  sleep 0.6
  cliclick "c:$((x + w / 2)),$((y + h / 2))"
  sleep 1
}

# ---- A: files and a report ----------------------------------------------------------------------

if want A; then
  log "A: files and a report"
  mkdir -p "$WORK/A"
  : >"$WORK/A/report.txt"
  open "$WORK/A"; sleep 2
  raise_win Finder A
  set_bounds Finder 700 300 1500 800
  begin "Archive October statements" || bad "A: recording started"
  raise_win Finder A
  osascript -e 'tell application "System Events" to keystroke "n" using {command down, shift down}' >/dev/null
  sleep 1.2
  type_text "October statements"; press_return; sleep 1
  edit_file "$WORK/A/report.txt"
  cliclick t:"Statements for October archived in the folder October statements."
  shortcut s; sleep 1
  finish review
  RUN=$(last_run)
  [ -d "$WORK/A/October statements" ] && ok "A: the folder was made" || bad "A: the folder was made"
  [ "$(q "select count(*) from event where run_id=$RUN and kind='shortcut' and keys='Cmd+Shift+N'")" -ge 1 ] \
    && ok "A: Cmd+Shift+N captured" || bad "A: Cmd+Shift+N captured ($(q "select group_concat(keys) from event where run_id=$RUN and kind='shortcut'"))"
  [ "$(q "select count(*) from frame where run_id=$RUN and app='Finder'")" -ge 1 ] && [ "$(q "select count(*) from frame where run_id=$RUN and app='TextEdit'")" -ge 1 ] \
    && ok "A: Finder and TextEdit frames" || bad "A: Finder and TextEdit frames"
  EXPORT=$RUNDIR/export-A; mkdir -p "$EXPORT"
  write_guide "$RUN"
  q "select (idx + 1) || '. [' || app || '] ' || title from step where run_id=$RUN order by idx" | tee -a "$LOG"
  [ "$(q "select count(*) from step where run_id=$RUN and coalesce(keep, 1 - detour) = 1 and lower(title || description) like '%folder%'")" -ge 1 ] \
    && ok "A: a step about the folder" || bad "A: a step about the folder"
  [ "$(q "select count(*) from step where run_id=$RUN and coalesce(keep, 1 - detour) = 1 and (lower(title || description) like '%report%' or lower(title || description) like '%save%')")" -ge 1 ] \
    && ok "A: a step about saving the report" || bad "A: a step about saving the report"
  close_win TextEdit report
  close_win Finder A
fi

# ---- B: keyboard-heavy editing --------------------------------------------------------------------

if want B; then
  log "B: keyboard-heavy editing"
  printf 'Line one\n' >"$WORK/shortcuts.txt"
  B_BEFORE=$(last_run)
  begin "Tidy the shortcuts note" || bad "B: recording started"
  edit_file "$WORK/shortcuts.txt"
  press_return
  cliclick t:"Line two typed here"
  shortcut a; shortcut c
  shortcut_key 125
  press_return
  shortcut v
  shortcut z
  shortcut s; sleep 1
  finish count
  RUN=$(last_run)
  [ "$RUN" != "$B_BEFORE" ] || bad "B: a new run was recorded"
  KEYS=$(q "select group_concat(keys, ' ') from event where run_id=$RUN and kind='shortcut'")
  log "B: shortcuts captured: $KEYS"
  missing=""
  for k in Cmd+A Cmd+C Cmd+V Cmd+Z Cmd+S Cmd+DownArrow; do
    case " $KEYS " in *" $k "*) ;; *) missing="$missing $k" ;; esac
  done
  [ -z "$missing" ] && ok "B: Cmd+A, C, V, Z, S and Cmd+DownArrow captured with the right labels" || bad "B: shortcuts missing:$missing"
  [ "$(q "select coalesce(sum(json_extract(payload, '\$.count')), 0) from event where run_id=$RUN and kind='keycount'")" -ge 15 ] \
    && ok "B: typing counted ($(q "select sum(json_extract(payload, '\$.count')) from event where run_id=$RUN and kind='keycount'") keys)" || bad "B: typing counted"
  [ "$(q "select count(*) from event where run_id=$RUN and kind='typed'")" = 0 ] \
    && ok "B: no typed text kept while the setting is off" || bad "B: typed text kept while the setting is off"
  close_win TextEdit shortcuts
fi

# ---- C: the same task four times -----------------------------------------------------------------

if want C; then
  log "C: four runs"
  printf 'Count\n' >"$WORK/tally.txt"
  for n in 1 2 3 4; do
    begin "Daily tally" || bad "C: run $n started"
    edit_file "$WORK/tally.txt"
    cliclick t:" $n"
    shortcut s
    sleep $((n * 3))
    finish count
  done
  TASK_C=$(q "select id from task where name='Daily tally'")
  [ "$(q "select count(*) from run where task_id=$TASK_C and status='final'")" = 4 ] && ok "C: four counted runs" || bad "C: four counted runs"
  ax press Handoff AXRadioButton Library >/dev/null; sleep 1.5
  LINE=$(handoff_text | grep -i "usually takes" | grep -m1 "4 runs")
  [ -n "$LINE" ] && ok "C: Library shows: $LINE" || bad "C: Library shows 'usually takes ... 4 runs' ($(handoff_text | grep -i 'usually\|took' | tr '\n' '|'))"
  close_win TextEdit tally
fi

# ---- D: an app excluded from the suggestions ------------------------------------------------------

if want D; then
  log "D: app exclusion"
  open -a Calculator; sleep 2
  front Handoff
  ax press Handoff AXRadioButton Settings >/dev/null; sleep 1.5
  ax press Handoff AXRadioButton App >/dev/null
  ax press Handoff AXButton "+ Calculator" >/dev/null && sleep 1
  [ "$(q "select count(*) from exclusion where kind='app' and pattern='Calculator'")" = 1 ] \
    && ok "D: Calculator excluded with one click from 'Open now'" || bad "D: Calculator excluded from the suggestions"
  printf 'Totals\n' >"$WORK/totals.txt"
  begin "Check the totals" || bad "D: recording started"
  edit_file "$WORK/totals.txt"
  front Calculator; sleep 1
  read -r cx cy cw ch <<<"$(window_rect Calculator)"
  cliclick "c:$((cx + cw / 2)),$((cy + ch / 2))"
  type_text "12+30="; sleep 2
  raise_win TextEdit totals; sleep 1
  cliclick t:" 42"
  shortcut s; sleep 1
  finish count
  RUN=$(last_run)
  [ "$(q "select (select count(*) from frame where run_id=$RUN and app='Calculator') + (select count(*) from event where run_id=$RUN and app='Calculator')")" = 0 ] \
    && ok "D: nothing captured from Calculator" || bad "D: nothing captured from Calculator"
  [ "$(q "select count(*) from pause where run_id=$RUN and reason='exclusion:Calculator' and ended_at is not null")" -ge 1 ] \
    && ok "D: a closed pause 'exclusion:Calculator'" || bad "D: a closed pause 'exclusion:Calculator' ($(q "select group_concat(reason) from pause where run_id=$RUN"))"
  # Take the rule away again through Settings.
  front Handoff
  ax press Handoff AXRadioButton Settings >/dev/null; sleep 1.5
  confirm_click AXButton Remove
  [ "$(q "select count(*) from exclusion where pattern='Calculator'")" = 0 ] && ok "D: rule removed in Settings" || bad "D: rule removed in Settings"
  front Calculator && shortcut q
  close_win TextEdit totals
fi

# ---- E: typed text, redacted in exports -----------------------------------------------------------

if want E; then
  log "E: typed text and redaction"
  front Handoff
  ax press Handoff AXRadioButton Settings >/dev/null; sleep 1.5
  ax press Handoff AXCheckBox "Record what I type" >/dev/null; sleep 0.8
  [ "$(q "select value from setting where key='capture_typed_text'")" = true ] && ok "E: 'Record what I type' switched on" || bad "E: 'Record what I type' switched on"
  : >"$WORK/contact.txt"
  begin "Update the supplier contact" || bad "E: recording started"
  edit_file "$WORK/contact.txt"
  cliclick t:"Contact jane.doe@example.com card 4111 1111 1111 1111 done"
  sleep 1.5
  shortcut s; sleep 1
  finish review
  RUN=$(last_run)
  q "select payload from event where run_id=$RUN and kind='typed'" | grep -q "4111 1111 1111 1111" \
    && ok "E: the typed text is kept on this computer" || bad "E: the typed text is kept on this computer"
  EXPORT=$RUNDIR/export-E; mkdir -p "$EXPORT"
  write_guide "$RUN"
  export_guide
  if grep -q "\[redacted\]" "$OUT/playbook.json" && ! grep -q "4111" "$OUT/playbook.json" && ! grep -q "jane.doe@example.com" "$OUT/playbook.json" \
     && ! grep -q "4111" "$OUT/guide.md" && ! grep -q "jane.doe@example.com" "$OUT/guide.md" && ! grep -q "4111" "$OUT/guide.html"; then
    ok "E: card number and email redacted in playbook.json, guide.md and guide.html"
  else
    bad "E: card number and email redacted in every export"
  fi
  front Handoff
  ax press Handoff AXRadioButton Settings >/dev/null; sleep 1.5
  ax press Handoff AXCheckBox "Record what I type" >/dev/null; sleep 0.8
  [ "$(q "select value from setting where key='capture_typed_text'")" = false ] && ok "E: switched off again" || bad "E: switched off again"
  close_win TextEdit contact
fi

# ---- F: review clean-up ---------------------------------------------------------------------------

if want F; then
  log "F: review clean-up"
  printf 'Private: customer list\n' >"$WORK/customer-jane.txt"
  open "$WORK"; sleep 2
  raise_win Finder "$(basename "$WORK")"
  set_bounds Finder 700 300 1500 800
  begin "Clean-up check" || bad "F: recording started"
  edit_file "$WORK/customer-jane.txt"
  cliclick t:" checked"; shortcut s; sleep 1
  raise_win Finder "$(basename "$WORK")"
  read -r fx fy fw fh <<<"$(window_rect Finder)"
  cliclick "c:$((fx + fw / 2)),$((fy + fh / 2))"; sleep 1.5
  finish review
  RUN=$(last_run)
  # Review lists apps by screenshots, then clicks and keys; Finder's "Remove all" is at its rank.
  FINDER_AT=$(q "select n from (select app, row_number() over (order by sum(f) desc, sum(e) desc) - 1 as n from (select app, 1 as f, 0 as e from frame where run_id=$RUN and deleted=0 union all select app, 0, 1 from event where run_id=$RUN and kind in ('click','shortcut','keycount','typed')) where app <> '' group by app collate nocase) where app='Finder'")
  [ -n "$FINDER_AT" ] && confirm_click AXButton "Remove all" "$FINDER_AT"
  [ "$(q "select (select count(*) from frame where run_id=$RUN and app='Finder' and deleted=0) + (select count(*) from event where run_id=$RUN and app='Finder')")" = 0 ] \
    && ok "F: 'Remove all' took everything from Finder out of the run" || bad "F: 'Remove all' for Finder"
  TITLE_AT=$(q "select n from (select window_title, row_number() over (order by count(*) desc) - 1 as n from (select window_title from frame where run_id=$RUN and deleted=0 union all select window_title from event where run_id=$RUN) where window_title <> '' group by window_title) where window_title like '%customer-jane%'")
  [ -n "$TITLE_AT" ] && confirm_click AXButton "Leave out" "$TITLE_AT"
  [ "$(q "select count(*) from frame where run_id=$RUN and window_title like '%customer-jane%'")" = 0 ] \
    && ok "F: 'Leave out' removed the window title naming the customer" || bad "F: 'Leave out' removed the title"
  confirm_click AXButton "Delete recording"
  sleep 1
  [ "$(q "select count(*) from run where id=$RUN")" = 0 ] && [ ! -d "$DATA/runs/$RUN" ] \
    && ok "F: 'Delete recording' removed the run and its screenshots" || bad "F: 'Delete recording' removed the run and its files"
  close_win TextEdit customer-jane
  close_win Finder "$(basename "$WORK")"
fi

osascript -e 'tell application "Handoff" to quit' >/dev/null 2>&1
summary
[ "$FAIL" -eq 0 ]
