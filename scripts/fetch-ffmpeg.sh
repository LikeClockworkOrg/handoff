#!/bin/sh
# Put the bundled ffmpeg for a target in src-tauri/binaries/ as handoff-ffmpeg-<target>, where
# Tauri expects it (docs/plan-video.md). Not plain "ffmpeg": the Linux packages install it in
# /usr/bin, where it would clash with the system's own ffmpeg. Downloads it from the release ffmpeg-$VERSION of LikeClockworkOrg/handoff-ffmpeg, made by
# scripts/build-ffmpeg.sh, and checks it against the sums below.
#
#   scripts/fetch-ffmpeg.sh [target...]     default: this computer's target
#
# Uses the GitHub CLI (gh), signed in, or $GH_TOKEN in CI. With $HANDOFF_FFMPEG_OUT set (a
# local build-ffmpeg.sh output folder) it copies from there instead.
set -eu
cd "$(dirname "$0")/.."

VERSION=9.0.2
# A public repository of its own: the builds read it without a token, and the GPL sources
# are there for anyone who gets the binary.
REPO=LikeClockworkOrg/handoff-ffmpeg
SUMS='9138d3357b556e90e00edc459331991be3c9830efcb3f1ccf1b677a91e1f4a98  ffmpeg-aarch64-apple-darwin
faeac04893f2e8b30b5029f35ffc9af4f989cac6000eff04ab2c692e9a635a5c  ffmpeg-x86_64-apple-darwin
a228bf2dde9d38ae8923576e21e54dd7cf1e4a234cb0c41c6f9a07c56fd971b4  ffmpeg-x86_64-pc-windows-msvc.exe
636e8a517d2d5ade2ccea4cccadb52d04989171989303bf91263f384997415ea  ffmpeg-x86_64-unknown-linux-gnu'

host() {
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) echo aarch64-apple-darwin ;;
    Darwin-x86_64) echo x86_64-apple-darwin ;;
    Linux-x86_64) echo x86_64-unknown-linux-gnu ;;
    MINGW*|MSYS*|CYGWIN*) echo x86_64-pc-windows-msvc ;;
    *) echo "error: no bundled ffmpeg for $(uname -s) $(uname -m)" >&2; exit 1 ;;
  esac
}

# shasum on macOS and Linux; Git Bash on Windows may only have sha256sum.
sum() {
  if command -v shasum >/dev/null 2>&1; then shasum -a 256 "$1"; else sha256sum "$1"; fi | awk '{ print $1 }'
}

mkdir -p src-tauri/binaries
for target in ${*:-$(host)}; do
  name=ffmpeg-$target
  case $target in *windows*) name=$name.exe ;; esac
  dest=src-tauri/binaries/handoff-$name
  want=$(echo "$SUMS" | awk -v n="$name" '$2 == n { print $1 }')
  [ -n "$want" ] || { echo "error: no sum for $name" >&2; exit 1; }
  if [ -f "$dest" ] && [ "$(sum "$dest")" = "$want" ]; then
    continue
  fi
  if [ -n "${HANDOFF_FFMPEG_OUT:-}" ]; then
    cp "$HANDOFF_FFMPEG_OUT/$name" "$dest"
  else
    gh release download "ffmpeg-$VERSION" --repo "$REPO" --pattern "$name" --output "$dest" --clobber
  fi
  [ "$(sum "$dest")" = "$want" ] || { rm -f "$dest"; echo "error: $name does not match its sum" >&2; exit 1; }
  chmod +x "$dest"
  echo "$dest"
done
