#!/bin/bash
# Build the Linux installers on this Mac, without GitHub Actions: the .deb, .rpm and AppImage for
# x86_64, as .github/workflows/release.yml makes them on ubuntu-24.04. Runs in Docker as an
# amd64 machine (emulated on Apple silicon, so slower than a native build: allow about an hour
# the first time).
#
#   scripts/linux-release.sh            installers in target/linux-release/
#
# Needs Docker. Works on a copy of the source, as scripts/linux-check.sh does, with its own
# caches (an amd64 build cannot share the native one's). The build output is kept in a Docker
# volume (handoff-linux-amd64-target, about 3 GB), not in a folder shared from the Mac: linuxdeploy
# copies read-only files into the AppImage's folder, and a shared folder will not let it replace
# or delete them on the next build. Four jobs (HANDOFF_LINUX_JOBS) so the
# release link fits in Docker's memory.

set -eu
cd "$(dirname "$0")/.."
ROOT=$(pwd)
CACHE=${HANDOFF_LINUX_CACHE:-$([ -d /Volumes/Globx ] && echo /Volumes/Globx/handoff-linux-cache || echo "$HOME/.cache/handoff-linux")}-amd64
OUT=$ROOT/target/linux-release
mkdir -p "$CACHE/registry" "$CACHE/git" "$CACHE/npm" "$CACHE/work" "$CACHE/tauri"
rm -rf "$OUT" && mkdir -p "$OUT"
# Tauri bundles the video encoder for the target being built.
scripts/fetch-ffmpeg.sh x86_64-unknown-linux-gnu >/dev/null
docker build -q --platform linux/amd64 -t handoff-linux-ci-amd64 -f scripts/linux-ci.Dockerfile scripts >/dev/null
docker run --rm --platform linux/amd64 \
  -v "$ROOT":/src:ro -v "$OUT":/out \
  -v handoff-linux-amd64-target:/target -v "$CACHE/registry":/usr/local/cargo/registry -v "$CACHE/git":/usr/local/cargo/git \
  -v "$CACHE/npm":/root/.npm -v "$CACHE/work":/work -v "$CACHE/tauri":/root/.cache/tauri \
  -e CARGO_TARGET_DIR=/target -e CARGO_BUILD_JOBS="${HANDOFF_LINUX_JOBS:-4}" \
  -e APPIMAGE_EXTRACT_AND_RUN=1 \
  handoff-linux-ci-amd64 bash -c '
    set -e
    # As in linux-check.sh: only changed files are copied, stamped with the time of copying.
    rsync -r --checksum --no-times --delete --exclude node_modules --exclude target --exclude .git /src/ /work/
    cd /work
    npm ci --no-audit --no-fund
    npx tauri build --bundles deb,rpm
    cp /target/release/bundle/deb/*.deb /target/release/bundle/rpm/*.rpm /out/
    # Newer AppImages (linuxdeploy'"'"'s plugins) carry the marker "AI 2" in bytes 8 to 10 of their
    # ELF header, and the amd64 emulation here then refuses to run them ("Exec format error").
    # Zeroing it changes nothing else. Tauri downloads the tools on its first AppImage build, so
    # that one may fail; the tools are kept in the cache, patched, and the build run again.
    unmark() { for f in /root/.cache/tauri/*.AppImage; do [ -f "$f" ] && printf "\0\0\0" | dd of="$f" bs=1 seek=8 count=3 conv=notrunc 2>/dev/null; done; true; }
    unmark
    npx tauri build --bundles appimage || { unmark; npx tauri build --bundles appimage; }
    cp /target/release/bundle/appimage/*.AppImage /out/
  '
ls -l "$OUT"
