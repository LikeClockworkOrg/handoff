# Releasing

A release is built by `.github/workflows/release.yml` when a tag `v<version>` is pushed (or run
by hand from the Actions tab). It builds installers for macOS (Apple Silicon and Intel), Windows
and Linux and attaches them to a draft release, which is published by hand.

1. Bump the version in `package.json`, `src-tauri/tauri.conf.json` and the workspace
   `Cargo.toml`, run `cargo update -w` and `npm install` so the lock files follow, and merge.
2. `git tag -a v0.3.0 -m "Handoff 0.3.0" && git push origin v0.3.0`.
3. When the four builds finish, check the draft on the Releases page and publish it.
4. Publishing copies the installers and notes to the public repository
   LikeClockworkOrg/handoff-releases (`.github/workflows/mirror.yml`, or by hand
   `scripts/mirror-release.sh v0.3.0`), where the download page finds them
   ([download-page.md](download-page.md)).

## The bundled ffmpeg

The video overview's encoder is not built by the release workflow: `scripts/build-ffmpeg.sh`
builds all four on a Mac (Docker for Linux, MinGW for Windows) and the binaries, their sources
and licences go on a release `ffmpeg-<version>` of the public repository
`LikeClockworkOrg/handoff-ffmpeg` (public, so the builds read it without a token and the GPL
sources are there for anyone). The workflows run
`scripts/fetch-ffmpeg.sh`, which downloads the one each build needs and checks it against the
sums written in that script. To update ffmpeg: change the versions and sums in
`build-ffmpeg.sh`, run it, publish the new `ffmpeg-<version>` release, and update `VERSION` and
`SUMS` in `fetch-ffmpeg.sh`.

## Signing and notarising the macOS app

Without this, macOS warns that it cannot check Handoff, and people must right-click it and choose
Open the first time. With it, the app is signed with a Developer ID certificate and notarised by
Apple, and opens like any other.

What you need once, from an Apple Developer Program membership (paid, per organisation or
person):

1. **A Developer ID Application certificate.** In Xcode → Settings → Accounts → Manage
   Certificates → + → Developer ID Application (or on developer.apple.com → Certificates).
   Then in Keychain Access, export it with its private key as a `.p12` file with a password.
2. **An app-specific password** for the Apple ID that is in the team: appleid.apple.com →
   Sign-In and Security → App-Specific Passwords.
3. **The team ID**: developer.apple.com → Membership details (10 characters).

Then add these repository secrets (GitHub → Settings → Secrets and variables → Actions):

| Secret | Value |
|---|---|
| `APPLE_CERTIFICATE` | the `.p12` file, base64: `base64 -i DeveloperID.p12 \| pbcopy` |
| `APPLE_CERTIFICATE_PASSWORD` | the `.p12` file's password |
| `APPLE_SIGNING_IDENTITY` | the certificate's name, e.g. `Developer ID Application: Like Clockwork (ABCDE12345)` |
| `APPLE_ID` | the Apple ID's email |
| `APPLE_PASSWORD` | the app-specific password |
| `APPLE_TEAM_ID` | the team ID |

The next release then signs and notarises the macOS builds; nothing else changes. To check a
build: `spctl -a -vv /Applications/Handoff.app` says `source=Notarized Developer ID`.

Locally, `scripts/mac-build.sh` already prefers a Developer ID certificate in the keychain over an
Apple Development one; notarising a local build is not needed for your own Mac.

## A notarised Mac build without GitHub Actions

`scripts/mac-release.sh` builds the DMG on this Mac (for its own architecture), signs it with
the Developer ID certificate, notarises it, staples the ticket and checks it with `spctl`. It
needs the certificate in the keychain and the notarisation login stored once, in your own
Terminal so the password stays out of logs and chats:

```
xcrun notarytool store-credentials handoff --apple-id <your Apple ID email> --team-id <team ID>
```

It asks for an app-specific password (appleid.apple.com → Sign-In and Security). Then
`scripts/mac-release.sh` leaves a ready DMG in `target/release/bundle/dmg/`, and
`scripts/mac-release.sh x86_64-apple-darwin` one for Intel Macs in
`target/x86_64-apple-darwin/release/bundle/dmg/`. While the release workflow has no Apple
secrets its Mac builds are unsigned: replace them in the draft with the notarised ones
(`gh release upload v<version> <dmg> --clobber`, the names match) and delete its
`Handoff_*.app.tar.gz` files, which are the same unsigned apps.

Notarisation needs the hardened runtime, which blocks the microphone unless the app asks for it:
`src-tauri/Entitlements.plist` does, for voice notes. Add any new protected resource there.
