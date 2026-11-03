#!/bin/bash
# End-to-end test of procedures (docs/plan-procedures.md) on macOS, on a fresh data folder.
#
#   scripts/mac-e2e-procedure.sh
#
# Needs what scripts/mac-e2e.sh needs. About 12 minutes; keep hands off the Mac.
#
# Records "Monthly supplier invoices" three times in Safari: the usual way; once with a second
# approval from Finance; once saving the remittance from an email instead of the portal. Writes
# each run's guide, builds the procedure and checks it finds the steps every run shares, the
# second approval as a step only some runs have, and portal-or-email as alternatives. Answers the
# question about the second approval, rebuilds, and checks the answer reached the step. Exports
# the procedure and checks the guide reads that way. Then corrects it: merges the email
# alternative into the download, undoes that, leaves the email run out and includes it again.
# Then compares the procedure with an earlier version, searches the library, and last exports
# the task as a handover pack and checks its overview and PDF.

set -u
cd "$(dirname "$0")/.."
ROOT=$(pwd)
E2E=$ROOT/scripts/e2e
APP=/Applications/Handoff.app
TASK="Monthly supplier invoices"
ANSWER="Only when the invoice is over 500 pounds"
BASE=${HANDOFF_E2E_DIR:-/tmp/handoff-e2e}
RUNDIR=$BASE/procedure-$(date +%Y%m%d-%H%M%S)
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
trap close_test_tabs EXIT   # even when a check stops the run early
preflight

WORK_B=(60 80 1180 860)
page() { # page <file> <title> <body html>
  cat >"$WORK/$1" <<EOF
<!doctype html><html><head><meta charset="utf-8"><title>$2</title><style>
body{font:19px/1.45 -apple-system,sans-serif;margin:0;color:#1d1d1f}header{background:#0f3d57;color:#fff;padding:16px 36px;font-weight:600}
main{padding:22px 36px}button{font:inherit;padding:11px 20px;margin:8px 12px 8px 0;border-radius:8px;border:1px solid #c8c8cd}
input{font:inherit;padding:9px 12px;border:1px solid #c8c8cd;border-radius:8px}.status{font-weight:600;color:#1a6531}</style></head><body>$3</body></html>
EOF
}
page portal.html "Supplier Portal" '<header>Supplier Portal</header><main><h1>Invoices awaiting approval</h1><p>Acme Ltd, invoice 1042, £1,250.00</p>
<button onclick="s.textContent=&quot;Approved&quot;">Approve invoice</button><button onclick="s.textContent=&quot;Downloaded&quot;">Download remittance</button><span class="status" id="s"></span></main>'
page approvals.html "Finance approvals" '<header>Finance approvals</header><main><h1>Second approval</h1><p>Invoices over £500 need a second approver.</p>
<button onclick="s.textContent=&quot;Requested&quot;">Request second approval</button><span class="status" id="s"></span></main>'
page email.html "Remittance advice - Inbox" '<header>Inbox</header><main><h1>Remittance advice</h1><p>From: accounts@acme.example</p>
<button onclick="s.textContent=&quot;Saved&quot;">Save attachment</button><span class="status" id="s"></span></main>'
page ledger.html "Remittance ledger" '<header>Remittance ledger</header><main><h1>Ledger</h1><input id="ref" aria-label="Reference" placeholder="Reference"><span class="status" id="sv"></span>
<script>addEventListener("keydown",e=>{if(e.metaKey&&e.key==="s"){e.preventDefault();sv.textContent="Saved"}})</script></main>'

has_win() { [ "$(osascript -e "tell application \"System Events\" to tell process \"$1\" to count (windows whose name contains \"$2\")" 2>/dev/null)" -gt 0 ] 2>/dev/null; }
close_own() { has_win "$1" "$2" && close_win "$1" "$2"; return 0; }
show_page() { # show_page <file> <title>
  open -a Safari "$WORK/$1"; sleep 2.5
  raise_win Safari "$2"
  set_bounds Safari "${WORK_B[@]}"
  sleep 0.8
}
latest_run() { q "select id from run order by started_at desc limit 1"; }

# A step ends at a window change or after a click more than 8 s after the last: wait 9 s between
# the actions that are separate steps.
record_run() { # record_run <variant: usual | second | email>
  local v=$1
  front Handoff
  ax press Handoff AXRadioButton Record >/dev/null; sleep 1
  click_at $(read -r x y w h <<<"$(rect_of Handoff AXTextField Task)"; echo $((x + w / 2)) $((y + h / 2))) "task field"
  shortcut a
  type_text "$TASK"
  cliclick kp:esc
  ax press Handoff AXButton Record >/dev/null || die "Record button"
  wait_for 10 sh -c "osascript -l JavaScript '$E2E/ax.js' text Handoff | grep -q 'active time'" || die "recording did not start"
  show_page portal.html "Supplier Portal"
  click_el Safari AXButton "Approve invoice" || die "approve"
  sleep 9
  if [ "$v" = second ]; then
    show_page approvals.html "Finance approvals"
    click_el Safari AXButton "Request second approval" || die "second approval"
    sleep 9
  fi
  if [ "$v" = email ]; then
    show_page email.html "Remittance advice"
    click_el Safari AXButton "Save attachment" || die "save attachment"
  else
    show_page portal.html "Supplier Portal"
    click_el Safari AXButton "Download remittance" || die "download"
  fi
  sleep 9
  show_page ledger.html "Remittance ledger"
  click_el Safari AXTextField "Reference" || die "reference"
  type_text "Acme 1042 paid"
  shortcut s
  sleep 3
  front Handoff
  ax press Handoff AXButton Stop >/dev/null || die "Stop"
  wait_for 10 rect_of Handoff AXButton "Review" || die "finished screen"
  for t in "Supplier Portal" "Finance approvals" "Remittance advice" "Remittance ledger"; do close_own Safari "$t"; done
  log "recorded the $v run ($(latest_run))"
  # Write its guide straight away, from the finished screen's Review.
  front Handoff
  ax press Handoff AXButton Review >/dev/null || die "Review button"
  sleep 2
  write_guide "$(latest_run)"
}

start_handoff
record_run usual
record_run second
record_run email
RUNS=$(q "select group_concat(id) from run order by started_at")
[ "$(q "select count(*) from run where ended_at is not null")" = 3 ] && ok "three runs recorded ($RUNS)" || die "three runs recorded"

[ "$(q "select count(distinct run_id) from step")" = 3 ] && ok "each run has a written guide" || die "each run has a written guide"

# ---- the procedure ----------------------------------------------------------------------------

front Handoff
ax press Handoff AXRadioButton Library >/dev/null; sleep 1.5
ax press Handoff AXButton Procedure >/dev/null || die "Procedure button"
sleep 1.5
ax press Handoff AXButton "Build the procedure" >/dev/null || die "Build the procedure button"
wait_for 300 sh -c "[ \$(sqlite3 'file:$DB?mode=ro' 'select count(*) from procedure') -gt 0 ]" || die "the procedure was not built"
sleep 1
PJSON=$(q "select json from procedure")
echo "$PJSON" | python3 -c '
import json, sys
p = json.load(sys.stdin)
for s in p["steps"]:
    print("%-12s %d/%d group=%s %s: %s" % (s["kind"], len(s["runs"]), len(p["runs"]), s["group"], s["app"], s["title"]))
' | tee -a "$LOG"
check "procedure: built from 3 runs" python3 -c "import json,sys; p=json.loads(sys.argv[1]); assert len(p['runs'])==3" "$PJSON"
check "procedure: the steps every run shares are core" python3 -c "import json,sys; p=json.loads(sys.argv[1]); assert sum(s['kind']=='core' for s in p['steps'])>=2" "$PJSON"
check "procedure: the second approval is a step only some runs have" python3 -c "
import json,sys; p=json.loads(sys.argv[1])
assert any(s['kind']=='conditional' and len(s['runs'])==1 and 'approv' in (s['title']+s['description']).lower() for s in p['steps']), 'no conditional approval step'" "$PJSON"
check "procedure: portal download and email are alternatives" python3 -c "
import json,sys; p=json.loads(sys.argv[1])
alts=[s for s in p['steps'] if s['kind']=='alternative']
groups={s['group'] for s in alts}
assert alts and len(groups)>=1 and any(len(s['runs'])==1 for s in alts) and any(len(s['runs'])==2 for s in alts), alts" "$PJSON"
check "procedure: written by the local model" python3 -c "import json,sys; assert json.loads(sys.argv[1])['written']" "$PJSON"

# ---- a question, answered ---------------------------------------------------------------------

TEXT=$(handoff_text)
echo "$TEXT" | grep -q "When do you do it" && ok "questions: asks when the second approval is done" || bad "questions: asks when the second approval is done"
# The questions are listed with alternatives first: answer the one about the second approval.
N=$(echo "$TEXT" | grep -E '^(Usually you|In [0-9]+ of [0-9]+ runs you did)' | grep -n 'When do you do it' | head -n 1 | cut -d: -f1)
ax press Handoff AXButton "Answer…" $((${N:-1} - 1)) >/dev/null || die "Answer button"
sleep 0.8
click_at $(read -r x y w h <<<"$(rect_of Handoff AXTextArea "")"; echo $((x + w / 2)) $((y + h / 2))) "answer field"
type_text "$ANSWER"
osascript -e 'tell application "System Events" to keystroke return using command down'
sleep 1.5
[ "$(q "select count(*) from note where text='$ANSWER'")" = 1 ] && ok "questions: the answer is saved as a note" || bad "questions: the answer is saved as a note"
BEFORE=$(q "select built_at from procedure")
ax press Handoff AXButton Rebuild >/dev/null || die "Rebuild button"
wait_for 300 sh -c "[ \$(sqlite3 'file:$DB?mode=ro' 'select built_at from procedure') != $BEFORE ]" || die "the procedure was not rebuilt"
sleep 1
PJSON=$(q "select json from procedure")
check "questions: the answer is on the second approval and nowhere else" python3 -c "
import json,sys; p=json.loads(sys.argv[1]); a=sys.argv[2]
s=[s for s in p['steps'] if a in s['notes']]
assert len(s)==1 and s[0]['kind']=='conditional' and 'approv' in (s[0]['title']+s[0]['description']).lower(), [(x['kind'],x['title']) for x in s]
print('condition:', s[0]['condition'])" "$PJSON" "$ANSWER"

# ---- export -----------------------------------------------------------------------------------

# With the video overview on (docs/plan-video.md): checked after the export.
ax press Handoff AXCheckBox "Also make a video overview" >/dev/null || bad "export: the video switch"
sleep 0.5
ax press Handoff AXButton "Export procedure…" >/dev/null || die "Export procedure button"
sleep 2
front Handoff
choose_folder "$EXPORT"
wait_for 30 sh -c "ls '$EXPORT'/*procedure*/guide.md" || die "export folder"
OUT=$(dirname "$(ls "$EXPORT"/*procedure*/guide.md | head -n 1)")
log "exported to $OUT"
grep -q "One of these" "$OUT/guide.md" && ok "export: alternatives read as one of these" || bad "export: alternatives read as one of these"
grep -q "(sometimes)" "$OUT/guide.md" && ok "export: the conditional step is marked sometimes" || bad "export: the conditional step is marked sometimes"
grep -q "$ANSWER" "$OUT/guide.md" && ok "export: the answer is in the guide as Why" || bad "export: the answer is in the guide as Why"
check "export: playbook.json has the procedure" python3 -c "import json; p=json.load(open('$OUT/playbook.json')); assert p['procedure']['of_runs']==3 and p['procedure']['steps']"
check "export: playbook.json validates against docs/procedure-schema.json" \
  npx -y ajv-cli@5 validate --spec=draft2020 -s "$ROOT/docs/procedure-schema.json" -d "$OUT/playbook.json"
grep -q "When: Only when the invoice is over 500 pounds" "$OUT/guide.md" && ok "export: the answer is the second approval's condition" \
  || bad "export: the answer is the second approval's condition"
check "export: guide.html embeds its screenshots" sh -c "grep -q 'data:image/webp;base64' '$OUT/guide.html'"
check_pdf "export:"
check_docx "export:"

# The video overview of the procedure: made, H.264, and its frames show the sometimes step and
# the alternatives with their tags, and every step's number out of the procedure's.
swiftc -O -o "$BIN/probe-video" "$E2E/probe-video.swift" 2>/dev/null || bad "video: building the probe"
if wait_for 180 test -f "$OUT/overview.mp4"; then
  "$BIN/probe-video" "$OUT/overview.mp4" >"$RUNDIR/probe.txt"
  log "video: $(tr '\n' ' ' <"$RUNDIR/probe.txt")"
  grep -q "codec avc1" "$RUNDIR/probe.txt" && grep -q "width 1280" "$RUNDIR/probe.txt" \
    && ok "video: the procedure's overview.mp4 is H.264 at 1280x720" || bad "video: overview.mp4 is H.264 at 1280x720"
  PAGES=$(python3 -c "import json; print(len(json.load(open('$OUT/overview.json'))['captions']))")
  DUR=$(sed -n 's/^duration //p' "$RUNDIR/probe.txt")
  : >"$RUNDIR/video-text.txt"
  for t in $(python3 -c "print(' '.join(str(x / 2) for x in range(5, int(float('$DUR') * 2) - 3)))"); do
    "$BIN/probe-video" "$OUT/overview.mp4" "$t" "$RUNDIR/vframe.png" text | sed -n "s/^text /$t /p" >>"$RUNDIR/video-text.txt"
  done
  grep -q "Only sometimes" "$RUNDIR/video-text.txt" && ok "video: the sometimes step is tagged Only sometimes" \
    || bad "video: the sometimes step is tagged Only sometimes"
  grep -q "One of 2 ways" "$RUNDIR/video-text.txt" && ok "video: the alternatives are tagged One of 2 ways" \
    || bad "video: the alternatives are tagged One of 2 ways"
  SEEN=$(grep -oE "Step [0-9]+ of $PAGES" "$RUNDIR/video-text.txt" | sort -u | wc -l | tr -d ' ')
  [ "$SEEN" -eq "$PAGES" ] && ok "video: every one of the $PAGES steps is shown, numbered out of $PAGES" \
    || bad "video: every step is shown, numbered out of $PAGES (saw $SEEN)"
  grep -q 'src="overview.mp4"' "$OUT/guide.html" && ok "video: the procedure's guide.html shows it" || bad "video: guide.html shows it"
else
  bad "video: the procedure's overview.mp4 made within three minutes"
fi
cat "$OUT/guide.md" >>"$LOG"

# ---- corrections --------------------------------------------------------------------------------
# Say the email remittance is the same step as the portal download: one step in every run, and
# only that step is written again. Undo it. Then leave the email run out as unusual.

rebuilt() { # rebuilt <built_at before>: wait for the next build
  wait_for 300 sh -c "[ \$(sqlite3 'file:$DB?mode=ro' 'select built_at from procedure') != $1 ]"
  sleep 1
  PJSON=$(q "select json from procedure")
}
# Choose an option of a <select>: open its menu, type the start of the option, press Return.
pick() { # pick <the select's shown value> <option text>
  ax press Handoff AXPopUpButton "$1" >/dev/null || return 1
  sleep 0.8
  osascript -e "tell application \"System Events\" to keystroke \"$2\"" -e 'delay 0.4' \
    -e 'tell application "System Events" to key code 36' >/dev/null
}
read -r EMAIL_IDX EMAIL_STEP DOWNLOAD_LABEL <<<"$(python3 -c "
import json,sys; p=json.loads(sys.argv[1]); st=p['steps']
alts=[i for i,s in enumerate(st) if s['kind']=='alternative']
e=min(alts, key=lambda i: len(st[i]['runs'])); d=max(alts, key=lambda i: len(st[i]['runs']))
n=0; num={}; last=None
for i,s in enumerate(st):
    if s['group'] is None or s['group']!=last: n+=1
    num[i]=n; last=s['group']
print(e, st[e]['members'][0], (str(num[d]) + '. ' + st[d]['title'])[:14])" "$PJSON")"
log "correcting: step $EMAIL_IDX (run step $EMAIL_STEP) is the same as '${DOWNLOAD_LABEL}...'"
TITLES_BEFORE=$(python3 -c "import json,sys; p=json.loads(sys.argv[1]); print('|'.join(sorted(s['title'] for s in p['steps'] if s['kind']=='core')))" "$PJSON")
BEFORE=$(q "select built_at from procedure")
ax press Handoff AXButton Correct "$EMAIL_IDX" >/dev/null || die "Correct button"
sleep 1
pick "Choose a step…" "$DOWNLOAD_LABEL" || die "Same step as"
rebuilt "$BEFORE" || die "the procedure was not rebuilt after the correction"
check "corrections: the email remittance and the download are one step in every run" python3 -c "
import json,sys; p=json.loads(sys.argv[1]); m=int(sys.argv[2])
s=[s for s in p['steps'] if m in s['members']][0]
assert s['kind']=='core' and len(s['runs'])==3, (s['kind'], s['runs'])
assert not any(x['kind']=='alternative' for x in p['steps'])" "$PJSON" "$EMAIL_STEP"
TITLES_AFTER=$(python3 -c "import json,sys; p=json.loads(sys.argv[1]); print('|'.join(sorted(s['title'] for s in p['steps'] if s['kind']=='core' and int(sys.argv[2]) not in s['members'])))" "$PJSON" "$EMAIL_STEP")
log "core steps before: $TITLES_BEFORE; after: $TITLES_AFTER"
[ "$TITLES_AFTER" = "$TITLES_BEFORE" ] \
  && ok "corrections: the steps it did not touch keep their wording" || bad "corrections: the steps it did not touch keep their wording"
handoff_text | grep -q "are one step" && ok "corrections: listed as one step, with Undo" || bad "corrections: listed as one step, with Undo"

BEFORE=$(q "select built_at from procedure")
ax press Handoff AXButton Undo >/dev/null || die "Undo button"
rebuilt "$BEFORE" || die "the procedure was not rebuilt after Undo"
check "corrections: Undo brings the alternatives back" python3 -c "
import json,sys; p=json.loads(sys.argv[1]); assert sum(s['kind']=='alternative' for s in p['steps'])>=2" "$PJSON"

EMAIL_RUN=$(q "select max(id) from run")
BEFORE=$(q "select built_at from procedure")
ax press Handoff AXButton "Leave out" 0 >/dev/null || die "Leave out button"
rebuilt "$BEFORE" || die "the procedure was not rebuilt after leaving a run out"
check "corrections: a run left out as unusual does not shape the procedure" python3 -c "
import json,sys; p=json.loads(sys.argv[1]); r=int(sys.argv[2])
assert p['excluded']==[r] and r not in p['runs'] and len(p['runs'])==2, (p['runs'], p['excluded'])
assert not any(s['kind']=='alternative' for s in p['steps'])" "$PJSON" "$EMAIL_RUN"
BEFORE=$(q "select built_at from procedure")
ax press Handoff AXButton "Include again" >/dev/null || die "Include again button"
rebuilt "$BEFORE" || die "the procedure was not rebuilt after including the run again"
check "corrections: Include again puts it back" python3 -c "
import json,sys; p=json.loads(sys.argv[1]); assert not p['excluded'] and len(p['runs'])==3" "$PJSON"

# ---- versions --------------------------------------------------------------------------------
# Each change of the steps kept a version: compared with the one where the email run was left
# out, the email remittance is new again and the download is one of several ways again.

VERSIONS=$(q "select count(*) from procedure_version")
[ "$VERSIONS" -ge 3 ] && ok "versions: each change of the steps is kept ($VERSIONS)" || bad "versions: each change of the steps is kept ($VERSIONS)"
ax show Handoff AXPopUpButton "Choose an earlier version…" >/dev/null
# The version built with the email run left out, as the menu names it ("30 Oct, 2 recordings").
LEFT_OUT_AT=$(q "select built_at from procedure_version where json like '%\"excluded\":[%' and json not like '%\"excluded\":[]%' order by built_at desc limit 1")
pick "Choose an earlier version…" "$(python3 -c "import datetime,sys; print(datetime.datetime.fromtimestamp(int(sys.argv[1])/1000).strftime('%-d %b'))" "$LEFT_OUT_AT"), 2" || die "Since"
sleep 1.5
CHANGED=$(handoff_text | grep -E '^(New|No longer done|Now only sometimes|Now done every time|Now one of several ways):' | tr '\n' '|')
log "changed since the version without the email run: $CHANGED"
echo "$CHANGED" | grep -q "Now one of several ways" && echo "$CHANGED" | grep -q "New:" \
  && ok "versions: what changed since the email run was left out" || bad "versions: what changed since the email run was left out ($CHANGED)"

# ---- search ----------------------------------------------------------------------------------

ax press Handoff AXRadioButton Library >/dev/null; sleep 1.5
click_at $(read -r x y w h <<<"$(rect_of Handoff AXSearchField Search || rect_of Handoff AXTextField Search)"; echo $((x + w / 2)) $((y + h / 2))) "search field"
type_text "remittance"
sleep 1.5
# Results are buttons: "30 Oct, 14:05 · step 3", then the text around the match.
FOUND=$(ax list Handoff 16 2>/dev/null | grep AXButton)
echo "$FOUND" | grep -qE '· step [0-9]+' && ok "search: finds steps that mention it" || bad "search: finds steps that mention it"
echo "$FOUND" | grep -q '· on screen' && ok "search: finds it in what was on screen" || bad "search: finds it in what was on screen"
RUN_DAY=$(python3 -c "import datetime,sys; print(datetime.datetime.fromtimestamp(int(sys.argv[1])/1000).strftime('%-d %b, %H:%M'))" "$(q "select max(r.started_at) from step s join run r on r.id = s.run_id where lower(s.title || ' ' || s.description) like '%remittance%'")")
ax press Handoff AXButton "$RUN_DAY · step" >/dev/null || die "search result"
sleep 2
rect_of Handoff AXRadioButton "2 Guide" >/dev/null && ok "search: a result opens the recording" || bad "search: a result opens the recording"
osascript -e 'tell application "System Events" to keystroke "a" using command down' >/dev/null
ax press Handoff AXRadioButton Library >/dev/null; sleep 1
# Clear the search so the Library lists the tasks again.
click_at $(read -r x y w h <<<"$(rect_of Handoff AXSearchField Search || rect_of Handoff AXTextField Search)"; echo $((x + w / 2)) $((y + h / 2))) "search field"
osascript -e 'tell application "System Events" to keystroke "a" using command down' -e 'tell application "System Events" to key code 51' >/dev/null
sleep 1

# ---- handover pack ------------------------------------------------------------------------------

PACK=$RUNDIR/pack
mkdir -p "$PACK"
ax press Handoff AXRadioButton Library >/dev/null; sleep 1.5
ax press Handoff AXButton "Handover pack…" >/dev/null || die "Handover pack button"
sleep 1
ax press Handoff AXCheckBox "$TASK" >/dev/null || die "task checkbox"
sleep 0.5
ax press Handoff AXButton "Export 1 task…" >/dev/null || die "Export pack button"
sleep 2
front Handoff
choose_folder "$PACK"
wait_for 60 sh -c "ls '$PACK'/handover-*/pack.json" || die "pack folder"
PDIR=$(dirname "$(ls "$PACK"/handover-*/pack.json | head -n 1)")
log "pack in $PDIR: $(ls "$PDIR" | tr '\n' ' ')"
check "pack: the task's procedure is in its own folder" python3 -c "
import json,os; p=json.load(open('$PDIR/pack.json')); t=p['tasks'][0]
assert len(p['tasks'])==1 and t['recordings']==3 and os.path.exists(os.path.join('$PDIR', t['folder'], 'guide.html')), t"
# The runs here are not counted yet, so there is no usual time; the last time and apps are known.
grep -q "Last done " "$PDIR/handover.md" && grep -q "Apps: Safari" "$PDIR/handover.md" && grep -q "Before you start" "$PDIR/handover.md" \
  && ok "pack: the overview says when it was last done, the apps and what it needs" \
  || bad "pack: the overview says when it was last done, the apps and what it needs"
pdftotext "$PDIR/handover.pdf" - | tr -s ' \n' ' ' | grep -q "One of these" \
  && ok "pack: handover.pdf has the overview and the procedure ($(pdfinfo "$PDIR/handover.pdf" | awk '/^Pages/ {print $2}') pages)" \
  || bad "pack: handover.pdf has the overview and the procedure"
textutil -convert txt -stdout "$PDIR/handover.docx" | grep -q "$TASK" && ok "pack: handover.docx has the task" || bad "pack: handover.docx has the task"
handoff_text | grep -q "Pack saved" && ok "pack: Library says it is saved" || bad "pack: Library says it is saved"

osascript -e 'tell application "Handoff" to quit' >/dev/null 2>&1
log "Handoff quit; reopen it normally to return to your own library"
summary
[ "$FAIL" -eq 0 ]
