#!/bin/bash
# Run the Linux CI job on this computer, in Docker: the frontend check and build, then the Rust
# build and tests, as .github/workflows/ci.yml does on ubuntu-24.04 (on this machine's CPU
# architecture). For when CI cannot run, and to try Linux changes before pushing.
#
#   scripts/linux-check.sh [cargo test arguments]
#
# Needs Docker. Works on a copy of the source, so this computer's node_modules are not touched.
# Builds without debug info and with four jobs (HANDOFF_LINUX_JOBS): linking the app's test
# binaries with debug info ran out of Docker's memory.
# Caches (cargo registry, build output, npm) go under $HANDOFF_LINUX_CACHE (default: the external
# drive when it is there).

set -eu
cd "$(dirname "$0")/.."
ROOT=$(pwd)
CACHE=${HANDOFF_LINUX_CACHE:-$([ -d /Volumes/Globx ] && echo /Volumes/Globx/handoff-linux-cache || echo "$HOME/.cache/handoff-linux")}
mkdir -p "$CACHE/target" "$CACHE/registry" "$CACHE/git" "$CACHE/npm" "$CACHE/work"
# Tauri checks the bundled ffmpeg is there when it builds.
scripts/fetch-ffmpeg.sh x86_64-unknown-linux-gnu >/dev/null
docker build -q -t handoff-linux-ci -f scripts/linux-ci.Dockerfile scripts >/dev/null
docker run --rm \
  -v "$ROOT":/src:ro \
  -v "$CACHE/target":/target -v "$CACHE/registry":/usr/local/cargo/registry -v "$CACHE/git":/usr/local/cargo/git \
  -v "$CACHE/npm":/root/.npm -v "$CACHE/work":/work \
  -e CARGO_TARGET_DIR=/target \
  -e CARGO_PROFILE_DEV_DEBUG=0 -e CARGO_PROFILE_TEST_DEBUG=0 -e CARGO_BUILD_JOBS="${HANDOFF_LINUX_JOBS:-4}" \
  handoff-linux-ci bash -c "
    set -e
    # The working copy stays between runs. Only files whose content changed are copied, and they
    # get the time of copying: with their original times, a file changed while an earlier run was
    # building could look older than that run's build output, and cargo would not rebuild it.
    rsync -r --checksum --no-times --delete --exclude node_modules --exclude target --exclude .git /src/ /work/
    cd /work
    npm ci --no-audit --no-fund
    npm run check
    npm run build
    cargo test --workspace --locked $*
  "
