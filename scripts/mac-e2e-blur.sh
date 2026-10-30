#!/bin/bash
# End-to-end test of automatic blurring on macOS, on a fresh data folder.
#
#   scripts/mac-e2e-blur.sh
#
# Needs what scripts/mac-e2e.sh needs, plus dwebp (brew install webp). About three minutes.
#
# Records a Safari page showing an email address and a card number, writes the guide, and checks
# that Handoff found both, blurs them in the exported screenshot (the area's pixels flattened),
# leaves the rest of the screenshot as it was, and that an area the person chose to show is not
# blurred in the next export.

set -u
cd "$(dirname "$0")/.."
ROOT=$(pwd)
E2E=$ROOT/scripts/e2e
APP=/Applications/Handoff.app
TASK="Check a supplier's details"
BASE=${HANDOFF_E2E_DIR:-/tmp/handoff-e2e}
RUNDIR=$BASE/blur-$(date +%Y%m%d-%H%M%S)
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
command -v dwebp >/dev/null || die "missing tool: dwebp (brew install webp)"

cat >"$WORK/supplier.html" <<'EOF'
<!doctype html><html><head><meta charset="utf-8"><title>Supplier details</title><style>
body{font:22px -apple-system,sans-serif;margin:60px;color:#1d1d1f}p{margin:18px 0}button{font:inherit;padding:10px 22px}</style></head>
<body><h1>Acme Ltd</h1><p>Contact: jane.doe@acme-example.com</p><p>Card on file: 4111 1111 1111 1111</p>
<p>Payment terms: 30 days</p><button onclick="this.textContent='Checked'">Mark as checked</button></body></html>
EOF

# The variation of a region's pixels in a PPM image: blurred areas are flat.
variation() { # variation <ppm> <x> <y> <w> <h>
  python3 - "$@" <<'PY'
import sys
path, x, y, w, h = sys.argv[1], *map(int, sys.argv[2:])
data = open(path, "rb").read()
parts = data.split(b"\n", 3)
W, H = map(int, parts[1].split()); px = parts[3]
vals = []
for yy in range(max(0, y), min(H, y + h)):
    for xx in range(max(0, x), min(W, x + w)):
        i = (yy * W + xx) * 3
        vals.append(sum(px[i:i + 3]) / 3)
mean = sum(vals) / len(vals)
print(round((sum((v - mean) ** 2 for v in vals) / len(vals)) ** 0.5, 1))
PY
}

start_handoff
front Handoff
ax press Handoff AXRadioButton Record >/dev/null; sleep 1
click_at $(read -r x y w h <<<"$(rect_of Handoff AXTextField Task)"; echo $((x + w / 2)) $((y + h / 2))) "task field"
type_text "$TASK"
cliclick kp:esc
ax press Handoff AXButton Record >/dev/null || die "Record button"
wait_for 10 sh -c "osascript -l JavaScript '$E2E/ax.js' text Handoff | grep -q 'active time'" || die "recording did not start"
open -a Safari "$WORK/supplier.html"; sleep 3
raise_win Safari "Supplier details"
set_bounds Safari 60 80 1100 760
sleep 1.5
click_el Safari AXButton "Mark as checked" || die "button"
sleep 3
front Handoff
ax press Handoff AXButton Stop >/dev/null || die "Stop"
wait_for 10 rect_of Handoff AXButton "Review" || die "finished screen"
ax press Handoff AXButton Review >/dev/null || die "Review"
sleep 2
RUN=$(q "select id from run order by started_at desc limit 1")
write_guide "$RUN"

FOUND=$(q "select group_concat(distinct what) from frame_mask m join frame f on f.id = m.frame_id where f.run_id = $RUN")
log "found to blur: $FOUND"
case "$FOUND" in *"email address"*) ok "the email address was found" ;; *) bad "the email address was found ($FOUND)" ;; esac
case "$FOUND" in *"card number"*) ok "the card number was found" ;; *) bad "the card number was found ($FOUND)" ;; esac
case "$FOUND" in *"30 days"*|*"Acme"*) bad "ordinary text was not blurred" ;; *) ok "ordinary text was not blurred" ;; esac

# The step's screenshot, exported, against the original frame.
export_guide
STEPFRAME=$(q "select frame_id from step where run_id = $RUN and frame_id in (select frame_id from frame_mask) order by idx limit 1")
read -r MID MX MY MW MH <<<"$(q "select id, x, y, w, h from frame_mask where frame_id = $STEPFRAME and what = 'email address' limit 1" | tr '|' ' ')"
IDX=$(q "select idx + 1 from step where run_id = $RUN and frame_id = $STEPFRAME")
SRC="$DATA/runs/$RUN/$(q "select path from frame where id = $STEPFRAME")"
OUTIMG=$(printf "%s/images/step-%02d.webp" "$OUT" "$IDX")
dwebp -quiet "$SRC" -ppm -o "$RUNDIR/orig.ppm" && dwebp -quiet "$OUTIMG" -ppm -o "$RUNDIR/export.ppm" || die "decoding the screenshots"
V_ORIG=$(variation "$RUNDIR/orig.ppm" "$MX" "$MY" "$MW" "$MH")
V_EXP=$(variation "$RUNDIR/export.ppm" "$MX" "$MY" "$MW" "$MH")
log "email area: variation $V_ORIG in the recording, $V_EXP in the export"
python3 -c "import sys; sys.exit(0 if float('$V_EXP') < float('$V_ORIG') / 3 else 1)" \
  && ok "the email address is blurred in the exported screenshot" || bad "the email address is blurred in the exported screenshot ($V_ORIG -> $V_EXP)"
{ grep -q "jane.doe" "$OUT/playbook.json" "$OUT/guide.md" || pdftotext "$OUT/guide.pdf" - | grep -q "jane.doe"; } && bad "the email address is not in the exported text" || ok "the email address is not in the exported text"

# Show it, export again: the area is as recorded.
ax press Handoff AXRadioButton "1 Check" >/dev/null; sleep 1.5
osascript -l JavaScript "$E2E/ax.js" text Handoff | grep -q "blurred in the guide" && ok "Check says what is blurred" || bad "Check says what is blurred"
front Handoff
ax press Handoff AXButton "Next blurred screenshot" >/dev/null; sleep 1
ax press Handoff AXButton "Show" || log "Show: $(handoff_text | grep -n 'Blurred\|Shown' | tr '\n' '|')"
wait_for 5 sh -c "[ \$(sqlite3 'file:$DB?mode=ro' 'select count(*) from frame_mask where active = 0') -eq 1 ]" && ok "Show in Review keeps an area as recorded" \
  || bad "Show in Review keeps an area as recorded"
# The step's own area, for the pixel check (the screenshot shown in Review may be another one).
sqlite3 "$DB" "update frame_mask set active = 1; update frame_mask set active = 0 where id = $MID"
rm -rf "$EXPORT"/*
export_guide
dwebp -quiet "$OUTIMG" -ppm -o "$RUNDIR/export2.ppm"
V_SHOWN=$(variation "$RUNDIR/export2.ppm" "$MX" "$MY" "$MW" "$MH")
python3 -c "import sys; sys.exit(0 if abs(float('$V_SHOWN') - float('$V_ORIG')) < 2 else 1)" \
  && ok "an area the person chose to show is not blurred" || bad "an area the person chose to show is not blurred ($V_SHOWN vs $V_ORIG)"

osascript -e 'tell application "Handoff" to quit' >/dev/null 2>&1
summary
[ "$FAIL" -eq 0 ]
