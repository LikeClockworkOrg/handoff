#!/bin/bash
# End-to-end test of the video overview on macOS, on a fresh data folder (docs/plan-video.md).
#
#   scripts/mac-e2e-video.sh
#
# Needs what scripts/mac-e2e.sh needs (Ollama with a model, Accessibility for the terminal).
# About five minutes.
#
# Records a real task in Safari (open the invoices, drag an approval limit, scroll down to confirm
# the payment), writes the guide with the local model, and exports it with "Also make a video
# overview" on. Then checks the video as a viewer gets it: an H.264 MP4 at 1280x720 and 30 frames
# a second, as long as its timeline says, each step's frame showing "Step k of n" and its caption
# (read off the frame by text recognition), guide.html showing it, the captions in overview.json
# from the model or the step titles, and no encoder left running. Then edits a caption, makes the
# video again and checks the frame shows the new caption.

set -u
cd "$(dirname "$0")/.."
ROOT=$(pwd)
E2E=$ROOT/scripts/e2e
APP=/Applications/Handoff.app
TASK="Approve a supplier invoice"
BASE=${HANDOFF_E2E_DIR:-/tmp/handoff-e2e}
RUNDIR=$BASE/video-$(date +%Y%m%d-%H%M%S)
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
clang -O2 -framework ApplicationServices -o "$BIN/hiddrag" "$E2E/hiddrag.c" || die "building the drag helper"
clang -O2 -framework ApplicationServices -o "$BIN/hidscroll" "$E2E/hidscroll.c" || die "building the scroll helper"
swiftc -O -o "$BIN/probe-video" "$E2E/probe-video.swift" 2>/dev/null || die "building the video probe"

cat >"$WORK/portal.html" <<'HTML'
<!doctype html><html><head><meta charset="utf-8"><title>Acme supplier portal</title><style>
body{font:20px -apple-system,sans-serif;margin:60px;color:#1d1d1f}input[type=range]{width:600px}
button{font:inherit;padding:10px 22px}.spacer{height:1400px}</style></head>
<body><h1>Acme supplier portal</h1>
<p><button onclick="inv.hidden=false">Open invoices</button></p>
<div id="inv" hidden><p>Invoice 1042 from Northwind: £4,200</p>
<p>Approval limit: <input type="range" min="0" max="10000" step="100" value="0" aria-label="Approval limit"
 oninput="v.textContent=this.value"> £<span id="v">0</span></p></div>
<div class="spacer"></div>
<p><button onclick="st.textContent='Payment confirmed'">Confirm payment</button> <span id="st"></span></p>
</body></html>
HTML

start_handoff
front Handoff
ax press Handoff AXRadioButton Record >/dev/null; sleep 1
click_at $(read -r x y w h <<<"$(rect_of Handoff AXTextField Task)"; echo $((x + w / 2)) $((y + h / 2))) "task field"
type_text "$TASK"
cliclick kp:esc
ax press Handoff AXButton Record >/dev/null || die "Record button"
wait_for 10 sh -c "osascript -l JavaScript '$E2E/ax.js' text Handoff | grep -q 'active time'" || die "recording did not start"
open -a Safari "$WORK/portal.html"; sleep 3
raise_win Safari "Acme supplier portal"
set_bounds Safari 60 80 1100 760
sleep 1.5
front Safari
click_el Safari AXButton "Open invoices" || die "Open invoices"
sleep 4
read -r sx sy sw sh <<<"$(rect_of Safari AXSlider "Approval limit")" || die "the slider"
y=$((sy + sh / 2)); x=$((sx + 8))
"$BIN/hiddrag" "$x" "$y" "$((x + 300))" "$y" 1500
sleep 6
cliclick m:600,500
"$BIN/hidscroll" -120 14
sleep 3
click_el Safari AXButton "Confirm payment" || die "Confirm payment"
sleep 3
front Handoff
ax press Handoff AXButton Stop >/dev/null || die "Stop"
wait_for 10 rect_of Handoff AXButton "Review" || die "finished screen"
ax press Handoff AXButton Review >/dev/null || die "Review"
sleep 2
RUN=$(q "select id from run order by started_at desc limit 1")
write_guide "$RUN"

# One long title, as the person might write it, so the model is asked to shorten it.
LONG="Open the invoices list in the Acme supplier portal and check every total"
sqlite3 "$DB" "update step set title = '$LONG' where run_id = $RUN and idx = 0" || die "giving step 1 a long title"
ax press Handoff AXRadioButton "1 Check" >/dev/null; sleep 0.5
ax press Handoff AXRadioButton "2 Guide" >/dev/null; sleep 1

# Export with the video switch on.
ax press Handoff AXRadioButton "3 Export" >/dev/null
sleep 1
ax press Handoff AXCheckBox "Also make a video overview" >/dev/null || die "the video switch"
sleep 0.5
[ "$(q "select value from setting where key = 'video_overview'")" = "true" ] \
  && ok "the video switch is on and remembered" || bad "the video switch is remembered"
T0=$(date +%s)
export_guide
wait_for 180 test -f "$OUT/overview.mp4" || die "overview.mp4 made within three minutes"
wait_for 10 sh -c "osascript -l JavaScript '$E2E/ax.js' text Handoff | grep -q 'Video saved'" \
  && ok "the export panel says the video is saved" || bad "the export panel says the video is saved"
VIDEO_S=$(( $(date +%s) - T0 ))
log "video made ${VIDEO_S}s after the export started: $(handoff_text | grep -E 'Captions by' | head -n 1)"
log "captions: $(python3 -c "import json; print(' | '.join(json.load(open('$OUT/overview.json'))['captions']))")"
log "titles:   $(python3 -c "import json; print(' | '.join(json.load(open('$OUT/overview.json'))['titles']))")"

# The file, as a viewer's player reads it.
"$BIN/probe-video" "$OUT/overview.mp4" >"$RUNDIR/probe.txt" || die "the video opens in AVFoundation"
log "video: $(tr '\n' ' ' <"$RUNDIR/probe.txt"), $(du -h "$OUT/overview.mp4" | cut -f1)"
grep -q "codec avc1" "$RUNDIR/probe.txt" && grep -q "width 1280" "$RUNDIR/probe.txt" && grep -q "height 720" "$RUNDIR/probe.txt" \
  && grep -q "fps 30" "$RUNDIR/probe.txt" && ok "overview.mp4 is H.264, 1280x720, 30 frames a second" \
  || bad "overview.mp4 is H.264, 1280x720, 30 frames a second"

# Its length is the timeline's: the cards, and each step by its caption's length.
check "the video is as long as its timeline" python3 -c "
import json
caps = json.load(open('$OUT/overview.json'))['captions']
step = lambda c: min(max(1.6 + 0.33 * len(c.split()), 2.2), 4.5)
frames = round(2.5 * 30) + sum(round(step(c) * 30) for c in caps) + round(2.0 * 30)
got = float(open('$RUNDIR/probe.txt').read().split('duration ')[1].split()[0])
print(f'{got:.2f} s, timeline {frames / 30:.2f} s')
assert abs(got - frames / 30) <= 0.1"

# Each step's frame, half way through its time: its number and its caption.
python3 - "$OUT/overview.json" >"$RUNDIR/slots.txt" <<'PY'
import json, sys
caps = json.load(open(sys.argv[1]))['captions']
step = lambda c: min(max(1.6 + 0.33 * len(c.split()), 2.2), 4.5)
t = round(2.5 * 30) / 30
for k, c in enumerate(caps):
    s = round(step(c) * 30) / 30
    print(f"{t + s * 0.6:.2f}\t{k + 1}\t{len(caps)}\t{c}")
    t += s
PY
missing=0
while IFS=$'\t' read -r at k n cap; do
  words=$("$BIN/probe-video" "$OUT/overview.mp4" "$at" "$RUNDIR/frame-$k.png" text | sed -n 's/^text //p' | tr '\n' ' ')
  # The caption band may shrink a long caption or end it in "…": look for its first three words.
  first=$(printf '%s' "$cap" | awk '{print $1, $2, $3}')
  if printf '%s' "$words" | grep -qF "Step $k of $n" && printf '%s' "$words" | grep -qiF "$first"; then :; else
    missing=$((missing + 1)); log "frame at ${at}s: wanted 'Step $k of $n' and '$first', read: $words"
  fi
done <"$RUNDIR/slots.txt"
STEPS_V=$(wc -l <"$RUNDIR/slots.txt" | tr -d ' ')
[ "$missing" -eq 0 ] && ok "every step's frame shows its number and caption ($STEPS_V steps)" \
  || bad "every step's frame shows its number and caption ($missing of $STEPS_V wrong)"

grep -q 'src="overview.mp4"' "$OUT/guide.html" && ok "guide.html shows the video" || bad "guide.html shows the video"
check "the captions are short, one per step, and short titles are used as they are" python3 -c "
import json
o = json.load(open('$OUT/overview.json'))
assert len(o['captions']) == len(o['titles']) == $STEPS_V
assert all(0 < len(c.split()) <= 12 for c in o['captions']), o['captions']
for c, t in zip(o['captions'], o['titles']):
    if len(t.split()) <= 7:
        assert c == t.rstrip('.'), (c, t)"
pgrep -f handoff-ffmpeg >/dev/null && bad "the encoder is not left running" || ok "the encoder is not left running"

# The long title went to the model: its caption is short and checked, or the title stands in;
# and the panel says how many captions the model wrote.
CAP1=$(python3 -c "import json; print(json.load(open('$OUT/overview.json'))['captions'][0])")
PANEL=$(handoff_text | grep -E "Captions by" | head -n 1)
log "long title: $LONG"
log "its caption: $CAP1"
log "panel: ${PANEL:-no model line}"
if [ "$(printf '%s' "$CAP1" | wc -w)" -ge 12 ]; then
  # The title (cut at twelve words) stood in: the model's caption failed its checks.
  [ -z "$PANEL" ] && ok "the long title stands in when the model's caption fails, and the panel names no model" \
    || bad "the panel names a model although the title stood in ($PANEL)"
else
  check "the model shortened the long title to a checked caption" python3 -c '
import sys
c = sys.argv[1]
assert 0 < len(c.split()) <= 9 and ". " not in c and not any(q in c for q in "\"\u201c\u201d"), c' "$CAP1"
  printf '%s' "$PANEL" | grep -q "for 1 of 2 steps" && ok "the panel says the model wrote 1 of 2 captions" \
    || bad "the panel says the model wrote 1 of 2 captions ($PANEL)"
fi

# Edit the first caption and make the video again, without the model.
BEFORE=$(stat -f %m "$OUT/overview.mp4")
# Words the first caption does not have, so the frame shows the edit and not the old caption.
NEW="Check and approve the Northwind invoice"
ax press Handoff AXButton "Edit captions" >/dev/null || die "Edit captions"
sleep 1
# Edit captions puts the cursor in the first caption, its text selected: paste over it. Safari
# overlaps Handoff's window, so bring Handoff forward first.
front Handoff
printf '%s' "$NEW" | pbcopy
osascript -e 'tell application "System Events" to keystroke "v" using command down' >/dev/null
sleep 0.5
ax press Handoff AXButton "Make again" >/dev/null || die "Make again"
wait_for 120 sh -c "[ \$(stat -f %m '$OUT/overview.mp4') -gt $BEFORE ] && osascript -l JavaScript '$E2E/ax.js' text Handoff | grep -q 'Video saved'" \
  || die "the video made again"
python3 -c "import json; assert json.load(open('$OUT/overview.json'))['captions'][0] == '$NEW'" \
  && ok "the edited caption is saved" || bad "the edited caption is saved"
words=$("$BIN/probe-video" "$OUT/overview.mp4" 3.6 "$RUNDIR/frame-edited.png" text | sed -n 's/^text //p' | tr '\n' ' ')
printf '%s' "$words" | grep -qF "Northwind invoice" && ok "the video made again shows the edited caption" \
  || { bad "the video made again shows the edited caption"; log "read: $words"; }

# Change the length to Short: the panel's estimate before making, the video's length after,
# and the length remembered.
ax press Handoff AXButton "Change length" >/dev/null || die "Change length"
sleep 0.5
ax press Handoff AXRadioButton Short >/dev/null || die "the Short length"
sleep 1
EST=$(handoff_text | sed -nE 's/^About (.*), (all|[0-9]+ of).*/\1/p' | head -n 1)
BEFORE=$(stat -f %m "$OUT/overview.mp4")
ax press Handoff AXButton "Make again at this length" >/dev/null || die "Make again at this length"
wait_for 120 sh -c "[ \$(stat -f %m '$OUT/overview.mp4') -gt $BEFORE ] && osascript -l JavaScript '$E2E/ax.js' text Handoff | grep -q 'Video saved'" \
  || die "the video made again at Short"
SHORT=$("$BIN/probe-video" "$OUT/overview.mp4" | sed -n 's/^duration //p')
log "Short: estimated $EST, made ${SHORT} s"
check "Short: the video is as long as the panel estimated" python3 -c "
est, got = '$EST', float('$SHORT')
secs = int(est.split()[0]) * 60 + int(est.split()[2]) if 'min' in est else int(est.split()[0])
assert abs(got - secs) <= 1, (est, got)"
[ "$(python3 -c "import json; print(json.load(open('$OUT/overview.json'))['length'])")" = short ] \
  && [ "$(q "select value from setting where key = 'video_length'")" = short ] \
  && ok "Short: the length is saved with the video and remembered" || bad "Short: the length is saved and remembered"

osascript -e 'tell application "Handoff" to quit' >/dev/null 2>&1
summary
[ "$FAIL" -eq 0 ]
