#!/bin/sh
# Build the macOS app and DMG, sign the app with a stable identity, and optionally install it.
#
#   scripts/mac-build.sh            build the app and the DMG, and sign the app
#   scripts/mac-build.sh --install  build the app only, sign it and replace /Applications/Handoff.app
#
# macOS ties Screen Recording, Accessibility and Input Monitoring grants to the app's signature.
# An ad-hoc signature is a hash of this exact build, so every rebuild loses the grants. Signing
# with a certificate (Apple Development is enough on your own Mac) keeps them across rebuilds.
# The identity is $HANDOFF_SIGNING_IDENTITY, else the first "Developer ID Application" or
# "Apple Development" identity in the keychain, else ad-hoc (with a warning).
set -eu
cd "$(dirname "$0")/.."

identity=${HANDOFF_SIGNING_IDENTITY:-}
if [ -z "$identity" ]; then
  identity=$(security find-identity -v -p codesigning 2>/dev/null \
    | sed -En 's/^ *[0-9]+\) [0-9A-F]+ "((Developer ID Application|Apple Development): .*)"$/\1/p' \
    | head -n 1)
fi

# Installing needs only the app; the DMG step drives Finder by AppleScript and can time out
# while tests keep Finder busy.
if [ "${1:-}" = "--install" ]; then
  npm run tauri build -- --bundles app
else
  npm run tauri build
fi

app=target/release/bundle/macos/Handoff.app
if [ -n "$identity" ]; then
  echo "Signing with: $identity"
  codesign --force --deep --sign "$identity" "$app"
else
  echo "warning: no signing identity found; signing ad-hoc. macOS will ask for permissions again after every rebuild." >&2
  codesign --force --deep --sign - "$app"
fi
codesign --verify --deep "$app"
codesign -d -r- "$app" 2>&1 | tail -n 1

if [ "${1:-}" = "--install" ]; then
  osascript -e 'tell application "Handoff" to quit' >/dev/null 2>&1 || true
  sleep 1
  rm -rf /Applications/Handoff.app
  cp -R "$app" /Applications/
  echo "Installed /Applications/Handoff.app"
fi
