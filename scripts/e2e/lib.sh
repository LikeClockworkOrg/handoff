#!/bin/bash
# Shared helpers for the macOS end-to-end scripts (scripts/mac-e2e.sh, scripts/mac-e2e-noisy.sh).
# The caller sets ROOT E2E APP RUNDIR DATA DB LOG BIN DISPLAYS CLICKS EXPORT before sourcing.

PASS=0
FAIL=0
RESULTS=()
T0=$(date +%s)

log() { printf '%s %s\n' "$(date +%H:%M:%S)" "$*" | tee -a "$LOG"; }
ok() { PASS=$((PASS + 1)); RESULTS+=("PASS  $1"); log "PASS  $1"; }
bad() { FAIL=$((FAIL + 1)); RESULTS+=("FAIL  $1"); log "FAIL  $1"; }
check() { # check "label" <command...>
  local label=$1; shift
  if "$@" >>"$LOG" 2>&1; then ok "$label"; else bad "$label"; fi
}
die() { bad "$1"; summary; exit 1; }
q() { sqlite3 "file:$DB?mode=ro" "$1"; }

summary() {
  echo
  echo "==== Handoff macOS end-to-end: $PASS passed, $FAIL failed, $(( $(date +%s) - T0 ))s ===="
  printf '%s\n' "${RESULTS[@]}"
  echo "Artifacts: $RUNDIR"
}

# ---- UI helpers -------------------------------------------------------------------------------

ax() { osascript -l JavaScript "$E2E/ax.js" "$@"; }

front() { osascript -e "tell application \"System Events\" to set frontmost of process \"$1\" to true" >/dev/null; sleep 0.6; }

# Rectangle "x y w h" of an element, in global points.
rect_of() { ax find "$@" 2>/dev/null; }

# Click the centre of an element and log it for the marker check.
click_el() { # click_el <process> <role> <name> [n] [label]
  local r x y w h
  r=$(rect_of "$1" "$2" "$3" "${4:-0}") || { log "not found: $*"; return 1; }
  read -r x y w h <<<"$r"
  click_at $((x + w / 2)) $((y + h / 2)) "${5:-$3}" "$x" "$y" "$w" "$h"
}

# Click a point; with a rectangle, log it as a harness click the guide should mark.
click_at() { # click_at x y label [rx ry rw rh]
  cliclick "c:$1,$2"
  if [ $# -ge 7 ]; then
    printf '{"x":%s,"y":%s,"label":"%s","rect":[%s,%s,%s,%s]}\n' "$1" "$2" "$3" "$4" "$5" "$6" "$7" >>"$CLICKS"
  else
    printf '{"x":%s,"y":%s,"label":"%s","rect":null}\n' "$1" "$2" "$3" >>"$CLICKS"
  fi
  sleep 0.4
}

handoff_text() { ax text Handoff 2>/dev/null; }

# Shortcuts and text through System Events: the modifier is set on each key event itself.
# (cliclick's kd:cmd sends a separate key-down whose state the next keys do not reliably carry.)
shortcut() { osascript -e "tell application \"System Events\" to keystroke \"$1\" using command down" >/dev/null; }
type_text() { osascript -e "tell application \"System Events\" to keystroke \"$1\"" >/dev/null; }

wait_for() { # wait_for <seconds> <command...>: polls until the command succeeds or time is up
  local deadline=$(( $(date +%s) + $1 )); shift
  while [ "$(date +%s)" -lt "$deadline" ]; do
    "$@" >/dev/null 2>&1 && return 0
    sleep 1
  done
  return 1
}

# Window placement and raising go through System Events (Accessibility), not the apps' own
# scripting, which would need a separate Automation grant per app.
set_bounds() { # set_bounds <process> x1 y1 x2 y2   (front window)
  osascript -e "tell application \"System Events\" to tell process \"$1\" to set position of window 1 to {$2, $3}" \
    -e "tell application \"System Events\" to tell process \"$1\" to set size of window 1 to {$(($4 - $2)), $(($5 - $3))}" >/dev/null 2>&1
}

raise_win() { # raise_win <process> <part of the window title>
  osascript -e "tell application \"System Events\" to tell process \"$1\" to perform action \"AXRaise\" of (first window whose name contains \"$2\")" >/dev/null 2>&1
  front "$1"
}

frontmost() { osascript -e 'tell application "System Events" to get name of first process whose frontmost is true' 2>/dev/null; }

close_win() { # close_win <process> <part of the window title>: only windows this script opened,
  # and only when that app really is in front, so Cmd+W never closes something else.
  raise_win "$1" "$2" || return 0
  [ "$(frontmost)" = "$1" ] && shortcut w && sleep 0.8
  return 0
}

window_rect() { # global points "x y w h" of a process's front window
  osascript -e "tell application \"System Events\" to tell process \"$1\" to get {position, size} of window 1" \
    | tr -d ' ' | tr ',' ' '
}


# ---- network watch ----------------------------------------------------------------------------
# Samples the connections Handoff (and, for information, Ollama) has open, four times a second,
# into $RUNDIR/net.log as "<ms> <process> <remote>". Very short connections between samples can
# be missed; the allowlist in crates/analyze/src/net.rs is the guarantee, this checks it holds.
netwatch_start() {
  : >"$RUNDIR/net.log"
  : >"$RUNDIR/net-phases.log"
  (
    while :; do
      for proc in handoff ollama; do
        if [ "$proc" = handoff ]; then pid=$(pgrep -f "$APP/Contents/MacOS/handoff" | head -n 1); else pid=$(pgrep -x ollama | head -n 1); fi
        [ -n "$pid" ] || continue
        lsof -nP -i -a -p "$pid" 2>/dev/null | awk -v p="$proc" -v t="$(python3 -c 'import time; print(int(time.time()*1000))')" \
          'NR > 1 && $9 ~ /->/ { split($9, a, "->"); print t, p, a[2] }'
      done >>"$RUNDIR/net.log"
      sleep 0.25
    done
  ) &
  NETWATCH_PID=$!
}
# Mark a span in which Handoff may download (installing a model the test asked for).
net_phase() { printf '%s %s\n' "$(python3 -c 'import time; print(int(time.time()*1000))')" "$1" >>"$RUNDIR/net-phases.log"; }
netwatch_check() {
  kill "$NETWATCH_PID" 2>/dev/null; wait "$NETWATCH_PID" 2>/dev/null
  local out
  out=$(python3 - "$RUNDIR/net.log" "$RUNDIR/net-phases.log" <<'PY'
import sys
local = ("127.0.0.1:", "[::1]:", "localhost:")
spans, start = [], None
for line in open(sys.argv[2]):
    t, what = line.split()
    if what == "download-begin": start = int(t)
    elif what == "download-end" and start is not None: spans.append((start - 500, int(t) + 2000)); start = None
seen = {"handoff": set(), "ollama": set()}
off = {"handoff": set(), "ollama": set()}
bad = set()
for line in open(sys.argv[1]):
    parts = line.split()
    if len(parts) != 3: continue
    t, proc, remote = int(parts[0]), parts[1], parts[2]
    seen[proc].add(remote)
    if remote.startswith(local): continue
    off[proc].add(remote)
    if proc == "handoff" and not any(a <= t <= b for a, b in spans):
        bad.add(remote)
print(len(seen["handoff"]), len(off["handoff"]), ",".join(sorted(bad)) or "-", ",".join(sorted(off["ollama"])) or "-")
PY
)
  local n_all n_off bad ollama_off
  read -r n_all n_off bad ollama_off <<<"$out"
  log "network: Handoff opened $n_all distinct connections, $n_off off this computer (downloads); Ollama off this computer: $ollama_off"
  if [ "$bad" = "-" ] && [ "$n_all" -gt 0 ]; then
    ok "network: Handoff connected only to this computer, apart from the model download it was asked for"
  else
    bad "network: Handoff connected only to this computer (unexpected: $bad; connections seen: $n_all)"
  fi
}

# Close the Safari tabs showing the tests' own pages (files under /tmp/handoff*), which earlier
# suites can leave behind: a later suite would record them as part of its task. Recognised by the
# address in the window's address bar, never by title, so other tabs are left alone. (Safari no
# longer reports a window's document through accessibility, so the address bar is read.) A "Save
# Password?" sheet left by the password suite on such a window is answered Not Now.
close_test_tabs() {
  local w
  for _ in $(seq 1 80); do
    w=$(osascript -l JavaScript -e '
    function run() {
      const p = Application("System Events").processes["Safari"];
      function field(e, d) {
        if (d > 3) return null;
        let kids = [];
        try { kids = e.uiElements(); } catch (x) { return null; }
        for (const k of kids) {
          try { if (k.role() === "AXTextField" && k.description() === "smart search field") return k; } catch (x) {}
          const f = field(k, d + 1);
          if (f) return f;
        }
        return null;
      }
      const ws = p.windows();
      for (let i = 0; i < ws.length; i++) {
        const f = field(ws[i], 0);
        let v = "";
        try { v = String(f.value()); } catch (x) {}
        if (/^file:\/\/(\/private)?\/tmp\/handoff/.test(v)) {
          // The password suite signs in on a test page; Safari then offers to save the test
          // password in a sheet that blocks closing the tab. Decline it.
          try {
            for (const sh of ws[i].sheets()) {
              for (const b of sh.buttons()) { if (b.name() === "Not Now") b.actions["AXPress"].perform(); }
            }
          } catch (x) {}
          ws[i].actions["AXRaise"].perform();
          return String(i);
        }
      }
      return "";
    }' 2>/dev/null)
    [ -n "$w" ] || return 0
    osascript -e 'tell application "System Events" to set frontmost of process "Safari" to true' \
      -e 'delay 0.3' -e 'tell application "System Events" to keystroke "w" using command down' >/dev/null 2>&1
    sleep 0.4
  done
}

# Tools, helpers, accessibility, Ollama, and the display layout (sets SX SY SW SH: the display
# Safari goes on, the second one when there is one).
preflight() {
  pgrep -x Safari >/dev/null && close_test_tabs
  log "run folder: $RUNDIR"
  # Keep the five newest earlier runs; each holds a data folder and an export.
  ls -dt "$(dirname "$RUNDIR")"/*/ 2>/dev/null | sed 's#/$##' | grep -E '/([a-z]+-)?[0-9]{8}-[0-9]{6}$' \
    | grep -vx "$RUNDIR" | tail -n +6 | while read -r old; do rm -rf "$old"; done
  for tool in cliclick sqlite3 npx cargo osascript clang pdftotext; do
    command -v "$tool" >/dev/null || die "missing tool: $tool"
  done
  [ -d "$APP" ] || die "Handoff is not installed at $APP"
  clang -O2 -Wno-deprecated-declarations -framework CoreGraphics -framework ImageIO -framework CoreFoundation \
    -o "$BIN/shot" "$E2E/shot.c" && clang -O2 -framework ApplicationServices -o "$BIN/axcheck" "$E2E/axcheck.c" \
    || die "building the screenshot and accessibility helpers"
  "$BIN/axcheck" >/dev/null || die "this terminal needs Accessibility (System Settings, Privacy & Security)"
  curl -sf http://127.0.0.1:11434/api/tags >/dev/null || die "Ollama is not running (brew services start ollama)"
  ok "preflight: tools, accessibility, Ollama"

  # Displays in global points, for the marker check: [{x,y,w,h,scale}].
  osascript -l JavaScript -e '
  ObjC.import("AppKit");
  const s = $.NSScreen.screens.js;
  const mainH = s[0].frame.size.height;
  JSON.stringify(s.map(d => ({ x: d.frame.origin.x, y: mainH - d.frame.origin.y - d.frame.size.height,
    w: d.frame.size.width, h: d.frame.size.height, scale: d.backingScaleFactor })));' >"$DISPLAYS"
  log "displays: $(cat "$DISPLAYS")"
  # Safari goes on the second display when there is one, so the mapping is tested on both.
  read -r SX SY SW SH <<<"$(osascript -l JavaScript -e "const d=$(cat "$DISPLAYS"); const t=d[1]||d[0]; [t.x,t.y,t.w,t.h].join(' ')")"
}

# Start Handoff on the fresh data folder and check it is there and its input hook works.
start_handoff() {
  osascript -e 'tell application "Handoff" to quit' >/dev/null 2>&1
  sleep 2
  pkill -f "$APP/Contents/MacOS/handoff" 2>/dev/null
  # HANDOFF_EXTRA_ENV: one more NAME=value for the app, e.g. HANDOFF_SHOW_IN_CAPTURE=1.
  open -a "$APP" --env HANDOFF_DATA_DIR="$DATA" ${HANDOFF_EXTRA_ENV:+--env "$HANDOFF_EXTRA_ENV"}
  wait_for 30 test -f "$DB" || die "Handoff did not create $DB"
  wait_for 20 rect_of Handoff AXRadioButton Settings || die "Handoff window did not appear"
  osascript -e 'tell application "System Events" to tell process "Handoff" to set position of window 1 to {60, 80}' \
    -e 'tell application "System Events" to tell process "Handoff" to set size of window 1 to {540, 760}' >/dev/null
  front Handoff
  # Handoff reads input only while recording, or for 20 s after Settings opens: open it, then
  # give the hook something to count, and wait for the tab's next refresh.
  ax press Handoff AXRadioButton Settings >/dev/null
  sleep 1
  for _ in 1 2 3; do cliclick m:+40,+0 w:50 m:-40,+0; done
  sleep 2.5
  handoff_text | grep -q "Kept in $DATA" && ok "1. fresh data folder via HANDOFF_DATA_DIR" || bad "1. Settings shows the test data folder"
  handoff_text | grep -q "Input hook verified" && ok "1. permissions granted and input hook verified" \
    || bad "1. Settings shows 'Input hook verified' (grant the three permissions first)"
}

# On the Review screen of run $1: install text recognition when needed and write the guide.
# Sets STEPS, MODEL_TITLES and GUIDE_S.
write_guide() {
  local RUN2=$1
  ax press Handoff AXRadioButton "2 Guide" >/dev/null
  sleep 1.5
  if handoff_text | grep -q "Text recognition is not installed"; then
    net_phase download-begin
    ax press Handoff AXButton "Install" >/dev/null
    wait_for 300 sh -c "osascript -l JavaScript '$E2E/ax.js' text Handoff | grep -q 'reads the words on each screenshot'" \
      && ok "5. text recognition models downloaded" || bad "5. text recognition models downloaded"
    net_phase download-end
  else
    ok "5. text recognition already installed"
  fi
  GUIDE_T0=$(date +%s)
  ax press Handoff AXButton "Write the guide" >/dev/null || die "5. Write the guide button"
  wait_for 600 sh -c "[ \$(sqlite3 'file:$DB?mode=ro' 'select count(*) from step where run_id=$RUN2') -gt 0 ] && ! osascript -l JavaScript '$E2E/ax.js' find Handoff AXButton Writing" \
    || die "5. guide was not written within 10 minutes"
  GUIDE_S=$(( $(date +%s) - GUIDE_T0 ))
  STEPS=$(q "select count(*) from step where run_id=$RUN2")
  MODEL_TITLES=$(q "select count(*) from step where run_id=$RUN2 and title not like 'Work in %'")
  log "steps: $(q "select (idx + 1) || '. ' || title from step where run_id=$RUN2 order by idx" | tr '\n' '|')"
  # One rejected title in a one-step guide says little; from two steps on, most must be the model's.
  if [ "$STEPS" -eq 1 ]; then
    ok "5. guide written in ${GUIDE_S}s: 1 step ($MODEL_TITLES model-written title)"
  elif [ "$STEPS" -gt 1 ] && [ $((MODEL_TITLES * 2)) -ge "$STEPS" ]; then
    ok "5. guide written in ${GUIDE_S}s: $STEPS steps, $MODEL_TITLES with model-written titles"
  else
    bad "5. guide has model-written titles ($MODEL_TITLES of $STEPS)"
  fi
}

# guide.pdf in $OUT says what guide.md says: its title, and every step's heading.
check_pdf() { # check_pdf <label prefix>
  local text missing=0 h
  text=$(pdftotext -layout "$OUT/guide.pdf" - 2>/dev/null) || { bad "$1 guide.pdf opens"; return; }
  while read -r h; do
    # Compare the start of each heading: a long one wraps onto a second line in the PDF.
    # Without Markdown's emphasis marks, which the PDF shows as styles.
    h=$(printf '%s' "$h" | sed -E 's/^ *#+ //; s/[*`]//g' | cut -c1-28)
    printf '%s' "$text" | tr -s ' \n' ' ' | grep -qF "$h" || { missing=$((missing + 1)); log "not in guide.pdf: $h"; }
  done < <(grep -E '^ *#{1,3} ' "$OUT/guide.md")
  [ "$missing" -eq 0 ] && ok "$1 guide.pdf has the guide's title and every heading ($(pdfinfo "$OUT/guide.pdf" | awk '/^Pages/ {print $2}') pages)" \
    || bad "$1 guide.pdf has the guide's title and every heading ($missing missing)"
}

# guide.docx opens (macOS reads it with textutil) and has the guide's title, every step's heading
# and a picture for every screenshot; the Notion zip holds guide.md and every image it uses.
check_docx() { # check_docx <label prefix>
  local text missing=0 h imgs
  text=$(textutil -convert txt -stdout "$OUT/guide.docx" 2>/dev/null) || { bad "$1 guide.docx opens"; return; }
  while read -r h; do
    h=$(printf '%s' "$h" | sed -E 's/^ *#+ //; s/[*`]//g' | cut -c1-28)
    printf '%s' "$text" | tr -s ' \n' ' ' | grep -qF "$h" || { missing=$((missing + 1)); log "not in guide.docx: $h"; }
  done < <(grep -E '^ *#{1,3} ' "$OUT/guide.md")
  # textutil reads the text but not the pictures: count the pictures inside the file.
  imgs=$(unzip -l "$OUT/guide.docx" | grep -c ' word/media/image')
  # Clips (.gif) are a note in the Word file, not a picture.
  [ "$missing" -eq 0 ] && [ "$imgs" -eq "$(grep -E '^ *!\[' "$OUT/guide.md" | grep -vc '\.gif)')" ] \
    && ok "$1 guide.docx has the guide's headings and every screenshot ($imgs)" \
    || bad "$1 guide.docx has the guide's headings and screenshots ($missing headings missing, $imgs images)"
  unzip -l "$OUT/guide-for-notion.zip" | grep -q " guide.md$" \
    && [ "$(unzip -l "$OUT/guide-for-notion.zip" | grep -c ' images/')" -eq "$(grep -c '^ *!\[' "$OUT/guide.md")" ] \
    && ok "$1 guide-for-notion.zip has guide.md and its images" || bad "$1 guide-for-notion.zip has guide.md and its images"
}

# In the folder dialog that is open: go to <path> and choose it. The path is pasted, not typed:
# typed keys can be lost when the Mac is busy, and the dialog then picks the folder it remembers.
choose_folder() { # choose_folder <path>
  local saved
  saved=$(pbpaste 2>/dev/null)
  printf '%s' "$1" | pbcopy
  osascript -e 'tell application "System Events" to keystroke "g" using {command down, shift down}' >/dev/null
  sleep 1
  osascript -e 'tell application "System Events" to keystroke "a" using command down' \
    -e 'tell application "System Events" to keystroke "v" using command down' >/dev/null
  sleep 0.6
  osascript -e 'tell application "System Events" to key code 36' >/dev/null
  sleep 1.5
  osascript -e 'tell application "System Events" to key code 36' >/dev/null
  printf '%s' "$saved" | pbcopy
}

# Export the guide on the Review screen into $EXPORT; sets OUT to the export folder.
export_guide() {
  ax press Handoff AXRadioButton "3 Export" >/dev/null
  sleep 1
  ax press Handoff AXButton "Export guide" >/dev/null || ax press Handoff AXButton "Export again" >/dev/null \
    || die "5. Export guide button"
  sleep 2
  front Handoff
  choose_folder "$EXPORT"
  wait_for 30 sh -c "ls '$EXPORT'/*/playbook.json" || die "5. export folder with playbook.json"
  OUT=$(dirname "$(ls "$EXPORT"/*/playbook.json | head -n 1)")
  log "exported to $OUT"
  ok "5. guide exported to a folder under /tmp"
  check_pdf "5."
  check_docx "5."
  check "5. playbook.json validates against docs/playbook-schema.json" \
    npx -y ajv-cli@5 validate --spec=draft2020 -s "$ROOT/docs/playbook-schema.json" -d "$OUT/playbook.json"
}
