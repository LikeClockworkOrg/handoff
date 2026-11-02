#!/bin/sh
# Build a signed and notarised macOS DMG on this Mac, without GitHub Actions.
#
#   scripts/mac-release.sh                        for this Mac's architecture
#   scripts/mac-release.sh x86_64-apple-darwin    for Intel Macs, built on Apple silicon
#
# Needs, once (see docs/releasing.md):
#   - a "Developer ID Application" certificate in the keychain;
#   - notarisation credentials stored as the keychain profile "handoff" (or $HANDOFF_NOTARY_PROFILE):
#     xcrun notarytool store-credentials handoff --apple-id <email> --team-id <team>
#
# The DMG is notarised and the ticket stapled to it, so it opens without a warning even offline.
set -eu
cd "$(dirname "$0")/.."

profile=${HANDOFF_NOTARY_PROFILE:-handoff}
identity=${HANDOFF_SIGNING_IDENTITY:-$(security find-identity -v -p codesigning \
  | sed -En 's/^ *[0-9]+\) [0-9A-F]+ "(Developer ID Application: .*)"$/\1/p' | head -n 1)}
case "$identity" in
  "Developer ID Application:"*) ;;
  *) echo "error: no Developer ID Application certificate in the keychain" >&2; exit 1 ;;
esac
xcrun notarytool history --keychain-profile "$profile" >/dev/null \
  || { echo "error: no notarisation credentials in the keychain profile \"$profile\"" >&2; exit 1; }

# Only the app from Tauri: its DMG step drives Finder and can fail to unmount ("Resource busy").
target=${1:-}
out=target/release
[ -n "$target" ] && out=target/$target/release
HANDOFF_TARGET="$target" HANDOFF_SIGNING_IDENTITY="$identity" scripts/mac-build.sh --app-only

scripts/check-css.sh

app=$out/bundle/macos/Handoff.app
codesign -dvv "$app" 2>&1 | grep -q 'flags=.*runtime' \
  || { echo "error: the app is not signed with the hardened runtime" >&2; exit 1; }

version=$(sed -En 's/^ *"version": "([^"]+)".*/\1/p' src-tauri/tauri.conf.json | head -n 1)
case "${target:-$(uname -m)}" in arm64 | aarch64*) arch=aarch64 ;; *) arch=x64 ;; esac
dmg=$out/bundle/dmg/Handoff_${version}_${arch}.dmg
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"
mkdir -p "$(dirname "$dmg")"
rm -f "$dmg"
hdiutil create -volname Handoff -srcfolder "$stage" -fs HFS+ -format UDZO -ov "$dmg"
codesign --force --sign "$identity" --timestamp "$dmg"

echo "Notarising $dmg (usually a few minutes)…"
xcrun notarytool submit "$dmg" --keychain-profile "$profile" --wait --output-format json \
  > "$out/notarisation.json"
status=$(sed -En 's/.*"status" *: *"([^"]+)".*/\1/p' "$out/notarisation.json")
if [ "$status" != "Accepted" ]; then
  id=$(sed -En 's/.*"id" *: *"([^"]+)".*/\1/p' "$out/notarisation.json")
  echo "error: notarisation $status" >&2
  [ -n "$id" ] && xcrun notarytool log "$id" --keychain-profile "$profile" >&2
  exit 1
fi
xcrun stapler staple "$dmg"
xcrun stapler validate "$dmg"
spctl -a -t open --context context:primary-signature -vv "$dmg"
shasum -a 256 "$dmg"
echo "Ready: $dmg"
