#!/bin/sh
# Build a signed and notarised macOS DMG on this Mac, without GitHub Actions.
#
#   scripts/mac-release.sh                        for this Mac's architecture
#   scripts/mac-release.sh x86_64-apple-darwin    for Intel Macs, built on Apple silicon
#
# Needs, once (see docs/releasing.md):
#   - a "Developer ID Application" certificate in the keychain;
#   - notarisation credentials, either of:
#     an App Store Connect API key: ASC_KEY_PATH (the .p8 file), ASC_KEY_ID and ASC_ISSUER_ID, set
#       or read from ~/.config/appstoreconnect/env (or $HANDOFF_NOTARY_ENV); needs no keychain;
#     the keychain profile "handoff" (or $HANDOFF_NOTARY_PROFILE):
#       xcrun notarytool store-credentials handoff --apple-id <email> --team-id <team>
#
# The DMG is notarised and the ticket stapled to it, so it opens without a warning even offline.
set -eu
cd "$(dirname "$0")/.."

env_file=${HANDOFF_NOTARY_ENV:-$HOME/.config/appstoreconnect/env}
if [ -z "${ASC_KEY_ID:-}" ] && [ -f "$env_file" ]; then
  set -a; . "$env_file"; set +a
fi
if [ -n "${ASC_KEY_ID:-}" ]; then
  # The key is read from its file by notarytool; nothing secret is printed.
  [ -f "${ASC_KEY_PATH:-}" ] || { echo "error: ASC_KEY_PATH is not a file" >&2; exit 1; }
  notary() { xcrun notarytool "$@" --key "$ASC_KEY_PATH" --key-id "$ASC_KEY_ID" --issuer "${ASC_ISSUER_ID:?}"; }
  creds="the App Store Connect API key $ASC_KEY_ID"
else
  profile=${HANDOFF_NOTARY_PROFILE:-handoff}
  notary() { xcrun notarytool "$@" --keychain-profile "$profile"; }
  creds="the keychain profile \"$profile\""
fi
identity=${HANDOFF_SIGNING_IDENTITY:-$(security find-identity -v -p codesigning \
  | sed -En 's/^ *[0-9]+\) [0-9A-F]+ "(Developer ID Application: .*)"$/\1/p' | head -n 1)}
case "$identity" in
  "Developer ID Application:"*) ;;
  *) echo "error: no Developer ID Application certificate in the keychain" >&2; exit 1 ;;
esac
notary history >/dev/null \
  || { echo "error: notarisation credentials not accepted: $creds" >&2; exit 1; }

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
notary submit "$dmg" --wait --output-format json \
  > "$out/notarisation.json"
status=$(sed -En 's/.*"status" *: *"([^"]+)".*/\1/p' "$out/notarisation.json")
if [ "$status" != "Accepted" ]; then
  id=$(sed -En 's/.*"id" *: *"([^"]+)".*/\1/p' "$out/notarisation.json")
  echo "error: notarisation $status" >&2
  [ -n "$id" ] && notary log "$id" >&2
  exit 1
fi
xcrun stapler staple "$dmg"
xcrun stapler validate "$dmg"
spctl -a -t open --context context:primary-signature -vv "$dmg"
shasum -a 256 "$dmg"
echo "Ready: $dmg"
