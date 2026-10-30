#!/bin/bash
# End-to-end test of the installed Handoff app on macOS, with synthetic input and no human.
#
#   scripts/mac-e2e.sh
#
# Needs: /Applications/Handoff.app with Screen Recording, Accessibility and Input Monitoring
# granted (sign it with scripts/mac-build.sh so the grants survive rebuilds); the terminal that
# runs this script allowed under Accessibility (synthetic clicks and UI scripting); cliclick
# (brew install cliclick); pdftotext (brew install poppler); sqlite3; Node (npx); Ollama running with a model; Rust (cargo).
# Keep hands off the mouse and keyboard while it runs (about five minutes).
#
# What it does:
#  1. starts Handoff on a fresh data folder (HANDOFF_DATA_DIR), so the real library is untouched;
#  2. adds a window-title exclusion "payslip" through Settings;
#  3. records the task "Monthly supplier invoices" twice through the UI: TextEdit (type, Cmd+S),
#     Finder, Safari (clicks on known buttons), a TextEdit document named payslip (excluded),
#     and, in the first run, 25 seconds idle;
#  4. checks the database: two runs, frames with app names and titles, clicks with coordinates,
#     Cmd+S, nothing from the excluded window, an exclusion pause, paused time, nothing from
#     Handoff itself or system prompts;
#  5. installs text recognition, writes the guide with the local model and exports it under
#     /tmp, then validates playbook.json against docs/playbook-schema.json;
#  6. checks that each exported click marker is drawn where the click was and on the control
#     that was clicked (scripts/e2e, crates/export/examples/check_markers.rs);
#  7. checks guide.html embeds its images, and that the Library says "usually takes … 2 runs";
#  8. checks that Handoff connected to nothing off this computer, apart from the text recognition
#     download it was asked for (connections sampled throughout; see docs/network.md).
#
# Exits non-zero when any check fails and prints a summary either way.

set -u
cd "$(dirname "$0")/.."
ROOT=$(pwd)
E2E=$ROOT/scripts/e2e
APP=/Applications/Handoff.app
TASK="Monthly supplier invoices"
NOTE="Only approve if the purchase order number matches the invoice"
BASE=${HANDOFF_E2E_DIR:-/tmp/handoff-e2e}
STAMP=$(date +%Y%m%d-%H%M%S)
RUNDIR=$BASE/$STAMP
DATA=$RUNDIR/data
WORK=$RUNDIR/work
EXPORT=$RUNDIR/export
BIN=$RUNDIR/bin
CLICKS=$RUNDIR/clicks.jsonl
DISPLAYS=$RUNDIR/displays.json
LOG=$RUNDIR/e2e.log
DB=$DATA/handoff.db
mkdir -p "$DATA" "$WORK" "$EXPORT" "$BIN"
: > "$CLICKS"


source "$E2E/lib.sh"

# ---- preflight --------------------------------------------------------------------------------

preflight

# ---- fixtures ---------------------------------------------------------------------------------

printf 'Supplier invoices, October\n' >"$WORK/notes.txt"
printf 'Payslip October\nSalary 4,210.00\n' >"$WORK/payslip-october.txt"
cat >"$WORK/portal.html" <<'EOF'
<!doctype html>
<html><head><meta charset="utf-8"><title>Supplier Portal - Invoices</title>
<style>
  body { font: 16px -apple-system, sans-serif; margin: 40px; }
  button { font-size: 18px; padding: 14px 28px; margin: 16px 16px 16px 0; }
  #status { margin-top: 24px; font-weight: 600; }
</style></head>
<body>
  <h1>Invoices awaiting approval</h1>
  <p>Acme Ltd, invoice 1042, 1,250.00</p>
  <button id="approve" onclick="document.getElementById('status').textContent='Invoice 1042 approved'">Approve invoice 1042</button>
  <button id="remit" onclick="document.getElementById('status').textContent='Remittance downloaded'">Download remittance</button>
  <div id="status">Waiting</div>
</body></html>
EOF

# ---- 1. start Handoff on a fresh data folder --------------------------------------------------

start_handoff
netwatch_start

# ---- 2. exclusion rule ------------------------------------------------------------------------

# Settings can still be settling (the permissions panel folds away once its check is done, which
# moves the field), so measure the field afresh on each try.
for _ in 1 2 3; do
  ax press Handoff AXRadioButton "Window title" >/dev/null
  sleep 1
  click_at $(read -r x y w h <<<"$(rect_of Handoff AXTextField "Window title contains")"; echo $((x + w / 2)) $((y + h / 2))) "exclusion field"
  shortcut a
  type_text payslip
  ax press Handoff AXButton Add >/dev/null
  sleep 1
  [ "$(q "select count(*) from exclusion where kind='title_regex' and pattern='payslip'")" = 1 ] && break
  log "exclusion not added yet, trying again"
done
[ "$(q "select count(*) from exclusion where kind='title_regex' and pattern='payslip'")" = 1 ] \
  && ok "2. exclusion 'payslip' added through Settings" || die "2. exclusion was not added"

# ---- 3. two recorded runs ---------------------------------------------------------------------

open_work() {
  open -a TextEdit "$WORK/notes.txt"; sleep 2.5
  raise_win TextEdit notes
  set_bounds TextEdit 640 120 1440 720
  open -a Safari "$WORK/portal.html"; sleep 4
  raise_win Safari "Supplier Portal"
  set_bounds Safari $((SX + 60)) $((SY + 80)) $((SX + 1160)) $((SY + 860))
  open "$WORK"; sleep 2
  raise_win Finder work
  set_bounds Finder 700 300 1500 800
}

record_run() { # record_run <n> <idle seconds>
  local n=$1 idle=$2
  log "run $n: start"
  front Handoff
  ax press Handoff AXRadioButton Record >/dev/null; sleep 1
  click_at $(read -r x y w h <<<"$(rect_of Handoff AXTextField Task)"; echo $((x + w / 2)) $((y + h / 2))) "task field"
  shortcut a
  type_text "$TASK"
  sleep 0.5
  cliclick kp:esc   # close the list of task names used before
  sleep 0.3
  ax list Handoff 12 | grep -q "AXTextField \[\"Task\",\"$TASK\"" || { log "task field does not hold the task name"; return 1; }
  ax press Handoff AXButton Record >/dev/null || return 1
  wait_for 10 sh -c "osascript -l JavaScript '$E2E/ax.js' text Handoff | grep -q 'active time'" || return 1

  # TextEdit: click into the text, add a line, save with Cmd+S.
  raise_win TextEdit notes
  sleep 0.5
  click_el TextEdit AXTextArea "" 0 "TextEdit text" || return 1
  cliclick kp:arrow-down kp:end
  cliclick t:" Acme 1042 approved (run $n)"
  sleep 0.5
  shortcut s
  sleep 1.5

  # Finder: select files in the work folder.
  raise_win Finder work
  read -r fx fy fw fh <<<"$(window_rect Finder)"
  click_at $((fx + fw / 2)) $((fy + fh / 2)) "Finder window" "$fx" "$fy" "$fw" "$fh"
  sleep 1

  # Safari: approve the invoice and download the remittance.
  raise_win Safari "Supplier Portal"
  sleep 1
  click_el Safari AXButton "Approve invoice 1042" 0 "Approve invoice 1042" || return 1
  sleep 1.5
  click_el Safari AXButton "Download remittance" 0 "Download remittance" || return 1
  if [ "$n" = 2 ]; then
    # A typed note during the recording, through Handoff's Record screen.
    front Handoff
    ax press Handoff AXButton "Add a note" >/dev/null || return 1
    sleep 0.6
    click_at $(read -r x y w h <<<"$(rect_of Handoff AXTextArea "")"; echo $((x + w / 2)) $((y + h / 2))) "note field"
    type_text "$NOTE"
    sleep 0.4
    ax press Handoff AXButton "Save note" >/dev/null || return 1
    sleep 0.8
    raise_win Safari "Supplier Portal"
  fi
  if [ "$idle" -gt 0 ]; then
    log "run $n: idle ${idle}s"
    sleep "$idle"
  fi

  # The excluded window: everything here must be dropped.
  open -a TextEdit "$WORK/payslip-october.txt"; sleep 2.5
  raise_win TextEdit payslip
  set_bounds TextEdit 700 200 1300 600
  sleep 1
  read -r px py pw ph <<<"$(window_rect TextEdit)"
  cliclick "c:$((px + pw / 2)),$((py + ph / 2))"   # deliberately not logged: must not be recorded
  cliclick kp:arrow-down kp:arrow-down kp:arrow-up  # keys too, without editing the document
  sleep 3
  close_win TextEdit payslip
  sleep 1

  # Back to the notes, then stop.
  raise_win TextEdit notes
  sleep 1
  click_el TextEdit AXTextArea "" 0 "TextEdit text" || return 1
  sleep 1
  front Handoff
  ax press Handoff AXButton Stop >/dev/null || return 1
  wait_for 10 rect_of Handoff AXButton "Count without reviewing" || return 1
  log "run $n: stopped"
}

open_work
RUN_T0=$(date +%s)
record_run 1 25 || die "3. run 1 could not be driven through the UI"
ax press Handoff AXButton "Count without reviewing" >/dev/null
sleep 1
record_run 2 0 || die "3. run 2 could not be driven through the UI"
RECORD_S=$(( $(date +%s) - RUN_T0 ))
ok "3. two runs recorded through the UI (${RECORD_S}s)"

# ---- 4. database checks -----------------------------------------------------------------------

TASK_ID=$(q "select id from task where name='$TASK'")
RUN1=$(q "select id from run where task_id=$TASK_ID order by started_at limit 1")
RUN2=$(q "select id from run where task_id=$TASK_ID order by started_at desc limit 1")
[ "$(q "select count(*) from run where task_id=$TASK_ID and ended_at is not null")" = 2 ] \
  && ok "4. two finished runs for '$TASK'" || bad "4. two finished runs for '$TASK'"
for r in "$RUN1" "$RUN2"; do
  apps=$(q "select group_concat(distinct app) from frame where run_id=$r and deleted=0")
  for a in TextEdit Finder Safari; do
    case ",$apps," in *",$a,"*) ok "4. run $r has $a frames" ;; *) bad "4. run $r has $a frames (got: $apps)" ;; esac
  done
  [ "$(q "select count(*) from frame where run_id=$r and window_title=''")" = 0 ] \
    && ok "4. run $r frames all have window titles" || bad "4. run $r frames all have window titles"
  [ "$(q "select count(*) from event where run_id=$r and kind='click' and x is not null and y is not null")" -ge 4 ] \
    && ok "4. run $r click events carry coordinates" || bad "4. run $r click events carry coordinates"
  [ "$(q "select count(*) from event where run_id=$r and kind='shortcut' and keys like '%Cmd+S%'")" -ge 1 ] \
    && ok "4. run $r has a Cmd+S shortcut event" || bad "4. run $r has a Cmd+S shortcut event ($(q "select group_concat(keys) from event where run_id=$r and kind='shortcut'"))"
  [ "$(q "select (select count(*) from frame where run_id=$r and window_title like '%payslip%') + (select count(*) from event where run_id=$r and window_title like '%payslip%')")" = 0 ] \
    && ok "4. run $r has nothing from the excluded window" || bad "4. run $r has nothing from the excluded window"
  [ "$(q "select count(*) from pause where run_id=$r and reason like 'exclusion:%' and ended_at is not null")" -ge 1 ] \
    && ok "4. run $r has a closed exclusion pause" || bad "4. run $r has a closed exclusion pause"
  [ "$(q "select paused_ms from run where id=$r")" -gt 0 ] \
    && ok "4. run $r paused_ms > 0 ($(q "select paused_ms from run where id=$r") ms)" || bad "4. run $r paused_ms > 0"
  [ "$(q "select count(*) from frame where run_id=$r and app in ('Handoff','UserNotificationCenter')")" = 0 ] \
    && ok "4. run $r never captured Handoff or system prompts" || bad "4. run $r never captured Handoff or system prompts"
done

# ---- 5. guide: OCR, model, export, schema -----------------------------------------------------

front Handoff
ax press Handoff AXButton Review >/dev/null || die "5. Review button after run 2"
sleep 2
write_guide "$RUN2"
export_guide

# ---- notes ------------------------------------------------------------------------------------

[ "$(q "select count(*) from note where run_id=$RUN2 and text='$NOTE' and source='typed'")" = 1 ] \
  && ok "notes: the note typed during run 2 is saved" || bad "notes: the note typed during run 2 is saved"
check "notes: playbook.json carries it on a step and in its notes list" \
  python3 -c "import json,sys; p=json.load(open('$OUT/playbook.json')); n='$NOTE'; assert any(n in s.get('notes',[]) for s in p['steps']); assert any(x['text']==n for x in p['notes'])"
grep -q "<strong>Why:</strong> $NOTE" "$OUT/guide.html" && ok "notes: guide.html shows it as Why" || bad "notes: guide.html shows it as Why"

# ---- 6. click markers -------------------------------------------------------------------------

check "6. click markers drawn where the clicks were, on the clicked controls" \
  cargo run -q --release -p handoff-export --example check_markers -- "$OUT" "$CLICKS" "$DISPLAYS"
grep -E "^(ok|FAIL|skip)|markers checked" "$LOG" | tail -n 20

# ---- 7. guide.html and Library ----------------------------------------------------------------

HTML=$OUT/guide.html
IMAGES=$(ls "$OUT"/images/*.webp 2>/dev/null | wc -l | tr -d ' ')
EMBEDDED=$(grep -o 'src="data:image/webp;base64,' "$HTML" | wc -l | tr -d ' ')
SIZE=$(wc -c <"$HTML" | tr -d ' ')
curl -sf "file://$HTML" -o /dev/null && [ "$EMBEDDED" -gt 0 ] && [ "$EMBEDDED" = "$IMAGES" ] && [ "$SIZE" -gt 20000 ] \
  && ok "7. guide.html opens and embeds all $IMAGES screenshots (${SIZE} bytes)" \
  || bad "7. guide.html embeds its screenshots ($EMBEDDED embedded, $IMAGES images, $SIZE bytes)"

[ "$(q "select count(*) from run where task_id=$TASK_ID and status='final'")" = 2 ] \
  && ok "7. both runs counted" || bad "7. both runs counted ($(q "select group_concat(status) from run where task_id=$TASK_ID"))"
ax press Handoff AXRadioButton Library >/dev/null
sleep 1.5
LIB=$(handoff_text | grep -i "usually takes" | head -n 1)
echo "$LIB" | grep -q "2 runs" && ok "7. Library shows: $LIB" || bad "7. Library shows 'usually takes … 2 runs' (got: $LIB)"
"$BIN/shot" "$RUNDIR/library.png" 0 >/dev/null 2>&1

# ---- network ----------------------------------------------------------------------------------

netwatch_check

# ---- clean up ---------------------------------------------------------------------------------

close_win TextEdit notes
close_win Safari "Supplier Portal"
close_win Finder work
osascript -e 'tell application "Handoff" to quit' >/dev/null 2>&1
log "Handoff quit; reopen it normally to return to your own library"

summary
[ "$FAIL" -eq 0 ]
