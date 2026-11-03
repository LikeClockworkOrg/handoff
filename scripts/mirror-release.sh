#!/bin/sh
# Copies a published Handoff release to the public repository LikeClockworkOrg/handoff-releases:
# its installers, the what's-new video, the update files when it has them, and its notes. The
# download page on likeclockwork.org (site/download.html) and, later, the app's update check read
# that repository, so this one, with the code, can stay private (docs/download-page.md).
#
#   scripts/mirror-release.sh v0.5.0
#
# Safe to run again: files already in the mirror are replaced. Uses gh, signed in. In CI
# (.github/workflows/mirror.yml) GH_TOKEN can write to the mirror and SOURCE_GH_TOKEN reads
# this repository.
set -eu
tag=${1:?usage: scripts/mirror-release.sh <tag>}
src=LikeClockworkOrg/handoff
dest=LikeClockworkOrg/handoff-releases

src_gh() {
  if [ -n "${SOURCE_GH_TOKEN:-}" ]; then GH_TOKEN=$SOURCE_GH_TOKEN gh "$@"; else gh "$@"; fi
}

dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT

[ "$(src_gh release view "$tag" -R "$src" --json isDraft -q .isDraft)" = false ] ||
  { echo "error: $tag is a draft: publish it first" >&2; exit 1; }
title=$(src_gh release view "$tag" -R "$src" --json name -q .name)
prerelease=$(src_gh release view "$tag" -R "$src" --json isPrerelease -q .isPrerelease)
# The newest published release here is the newest there; an older one mirrored later is not.
latest=$(src_gh release view -R "$src" --json tagName -q .tagName)
[ "$tag" = "$latest" ] && is_latest=true || is_latest=false

# The notes, without what only this private repository can show: pictures served from it (the
# what's-new animation) would be broken images there. The video is mirrored instead.
src_gh release view "$tag" -R "$src" --json body -q .body |
  sed -e '/^!\[[^]]*\](https:\/\/github\.com\/LikeClockworkOrg\/handoff\//d' \
      -e "s/^The same as a video: /What's new, as a short video: /" |
  sed -e '/./,$!d' > "$dir/notes.md"

mkdir "$dir/files"
src_gh release download "$tag" -R "$src" -D "$dir/files" \
  -p '*.dmg' -p '*.exe' -p '*.msi' -p '*.deb' -p '*.rpm' -p '*.AppImage' -p '*.mp4' \
  -p '*.app.tar.gz' -p '*.sig' -p 'latest.json'
ls "$dir/files"

if gh release view "$tag" -R "$dest" >/dev/null 2>&1; then
  gh release upload "$tag" -R "$dest" --clobber "$dir"/files/*
  gh release edit "$tag" -R "$dest" --title "$title" --notes-file "$dir/notes.md" \
    --prerelease="$prerelease" --latest="$is_latest"
else
  gh release create "$tag" -R "$dest" --title "$title" --notes-file "$dir/notes.md" \
    --prerelease="$prerelease" --latest="$is_latest" "$dir"/files/*
fi
echo "https://github.com/$dest/releases/tag/$tag"
