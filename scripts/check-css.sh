#!/bin/sh
# Check the built stylesheet for page-level rules that are not scoped to one window.
# All windows (main, note, follow) share one stylesheet, so a bare `body {…}` or `#app {…}` from a
# component's :global() applies to every window. In 0.3.0 the follow window's
# `body { overflow: hidden }` took away the main window's scrolling.
#
#   npm run build && scripts/check-css.sh
set -eu
cd "$(dirname "$0")/.."
css=$(ls dist/assets/*.css)
# Rules on body, html or #app, other than the base ones in src/app.css.
found=$(tr '}' '\n' < $css | grep -E '(^|,)(html|body|#app)\{' \
  | grep -v -x -F -e 'body{background:var(--bg);min-height:100vh;margin:0' \
       -e '#app{max-width:640px;margin:0 auto;padding:12px 16px 24px' || true)
if [ -n "$found" ]; then
  echo "error: page-level rules not scoped to a window (use html[data-view=\"…\"]):" >&2
  echo "$found" >&2
  exit 1
fi
echo "Stylesheet: no unscoped page-level rules."
