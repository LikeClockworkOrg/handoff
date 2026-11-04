#!/bin/bash
# Build every installer on this Mac and put them on a draft GitHub release, without GitHub
# Actions (docs/releasing.md):
#
#   scripts/release-local.sh v0.6.0 notes.md     build what is missing, then make the draft
#   scripts/release-local.sh v0.6.0 notes.md mac  only some: mac, windows, linux (any of them)
#
# Builds, each into target/release-local/<tag>/ and skipped when its files are already there (so a
# failed step can be run again without redoing the others; delete the folder to start over):
#   mac      Handoff_<v>_aarch64.dmg and Handoff_<v>_x64.dmg, signed and notarised (mac-release.sh)
#   windows  Handoff_<v>_x64-setup.exe, cross-built (windows-release.sh); no .msi
#   linux    .deb, .rpm and AppImage for x86_64, in Docker (linux-release.sh)
# Then a draft release <tag> on this repository with the notes and every file built. Check it on
# the Releases page, publish it (gh release edit <tag> --draft=false), and copy it to the public
# mirror: scripts/mirror-release.sh <tag>.
#
# Run from a clean checkout of the commit to release, with the version already bumped.

set -eu
cd "$(dirname "$0")/.."
tag=${1:?usage: scripts/release-local.sh <tag> <notes.md> [mac] [windows] [linux]}
notes=${2:?usage: scripts/release-local.sh <tag> <notes.md> [mac] [windows] [linux]}
shift 2
parts=${*:-mac windows linux}
[ -f "$notes" ] || { echo "error: no notes file $notes" >&2; exit 1; }
notes=$(cd "$(dirname "$notes")" && pwd)/$(basename "$notes")

version=$(sed -En 's/^ *"version": "([^"]+)".*/\1/p' src-tauri/tauri.conf.json | head -n 1)
[ "$tag" = "v$version" ] || { echo "error: $tag does not match the app's version $version" >&2; exit 1; }
[ -z "$(git status --porcelain --untracked-files=no)" ] || { echo "error: uncommitted changes" >&2; exit 1; }
commit=$(git rev-parse HEAD)

OUT=target/release-local/$tag
mkdir -p "$OUT"
log() { printf '%s %s\n' "$(date +%H:%M:%S)" "$*"; }
have() { for f in "$@"; do [ -s "$OUT/$f" ] || return 1; done; }

for part in $parts; do
  case $part in
    mac)
      if have "Handoff_${version}_aarch64.dmg" "Handoff_${version}_x64.dmg"; then log "mac: already built"; continue; fi
      log "mac: Apple silicon"
      scripts/mac-release.sh
      cp "target/release/bundle/dmg/Handoff_${version}_aarch64.dmg" "$OUT/"
      log "mac: Intel"
      scripts/mac-release.sh x86_64-apple-darwin
      cp "target/x86_64-apple-darwin/release/bundle/dmg/Handoff_${version}_x64.dmg" "$OUT/"
      ;;
    windows)
      if have "Handoff_${version}_x64-setup.exe"; then log "windows: already built"; continue; fi
      log "windows"
      scripts/windows-release.sh
      cp "target/x86_64-pc-windows-msvc/release/bundle/nsis/Handoff_${version}_x64-setup.exe" "$OUT/"
      ;;
    linux)
      if have "Handoff_${version}_amd64.deb" "Handoff-${version}-1.x86_64.rpm" "Handoff_${version}_amd64.AppImage"; then
        log "linux: already built"; continue
      fi
      log "linux"
      scripts/linux-release.sh
      cp target/linux-release/* "$OUT/"
      ;;
    *) echo "error: unknown part $part (mac, windows or linux)" >&2; exit 1 ;;
  esac
done

log "files:"
ls -l "$OUT"

# The draft: created at this commit if it does not exist, and every file uploaded (replacing any
# of the same name).
if gh release view "$tag" >/dev/null 2>&1; then
  log "release $tag exists: uploading to it"
else
  gh release create "$tag" --draft --target "$commit" --title "Handoff $tag" --notes-file "$notes"
fi
gh release upload "$tag" "$OUT"/* --clobber
log "draft ready: gh release view $tag --web; then gh release edit $tag --draft=false and scripts/mirror-release.sh $tag"
