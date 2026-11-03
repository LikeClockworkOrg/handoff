#!/bin/bash
# The whole macOS cohort: the standard end-to-end run, the noisy session, the scenarios, the menu
# bar, procedures, password fields, automatic blurring, scrolling, following a guide, the shared library, clips, the video overview and branding, one after the other, with a summary
# table. About an hour; keep hands off the Mac.
#
#   scripts/mac-cohort.sh
#
# Each suite keeps its own artifacts under /tmp/handoff-e2e; their output is saved next to the
# table in /tmp/handoff-e2e/cohort-<time>/.

set -u
cd "$(dirname "$0")/.."
OUT=${HANDOFF_E2E_DIR:-/tmp/handoff-e2e}/cohort-$(date +%Y%m%d-%H%M%S)
mkdir -p "$OUT"
status=0
rows=()
for suite in mac-e2e mac-e2e-noisy mac-e2e-scenarios mac-e2e-menubar mac-e2e-procedure mac-e2e-password mac-e2e-blur mac-e2e-scroll mac-e2e-follow mac-e2e-clip mac-e2e-video mac-e2e-brand; do
  start=$(date +%s)
  scripts/$suite.sh >"$OUT/$suite.txt" 2>&1
  code=$?
  [ $code -ne 0 ] && status=1
  line=$(grep -E "^==== " "$OUT/$suite.txt" | tail -n 1)
  rows+=("$(printf '%-20s %-6s %5ss  %s' "$suite" "$([ $code -eq 0 ] && echo PASS || echo FAIL)" "$(( $(date +%s) - start ))" "${line#==== }")")
  grep -E "^FAIL" "$OUT/$suite.txt" | sed "s/^/    $suite: /" >>"$OUT/failures.txt"
done
{
  echo "Handoff macOS cohort, $(date '+%Y-%m-%d %H:%M')"
  printf '%s\n' "${rows[@]}"
  [ -s "$OUT/failures.txt" ] && { echo "Failures:"; cat "$OUT/failures.txt"; }
  echo "Output: $OUT"
} | tee "$OUT/summary.txt"
exit $status
