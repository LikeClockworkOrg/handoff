# Releasing

Every installer is built on a Mac, without GitHub Actions, by `scripts/release-local.sh`:

1. Bump the version in `package.json`, `src-tauri/tauri.conf.json` and the workspace
   `Cargo.toml`, run `cargo update -w` and `npm install` so the lock files follow, and merge.
2. On a clean checkout of that commit, write the release notes to a file and run
   `scripts/release-local.sh v0.6.0 notes.md`. It builds into `target/release-local/v0.6.0/`,
   skipping what is already there, so a failed step can be run again alone
   (`scripts/release-local.sh v0.6.0 notes.md linux`):

   | Part | Script | Makes | Time |
   |---|---|---|---|
   | `mac` | `mac-release.sh`, twice | `Handoff_<v>_aarch64.dmg`, `Handoff_<v>_x64.dmg`, signed and notarised | notarising: minutes to an hour |
   | `windows` | `windows-release.sh` | `Handoff_<v>_x64-setup.exe` (NSIS), cross-built with cargo-xwin | a few minutes |
   | `linux` | `linux-release.sh` | `.deb`, `.rpm`, AppImage for x86_64, in Docker (amd64, emulated) | 15 minutes, about an hour the first time |

   Then it creates the draft release (and so the tag) at that commit and uploads every file.
3. Check the draft on the Releases page, then publish it: `gh release edit v0.6.0 --draft=false`.
4. Copy it to the public repository LikeClockworkOrg/handoff-releases, where the download page
   finds it ([website.md](website.md)): `scripts/mirror-release.sh v0.6.0`
   (`.github/workflows/mirror.yml` does this on publishing when Actions can run).

A release may carry only some platforms (0.5.1 was first Mac only): the download page takes each
file from the newest release that has one.

**Not built on a Mac:** the Windows `.msi` (WiX runs only on Windows). The `.exe` installer is
what most people use; the MSI, for IT departments, stays at the last release that had one.
`.github/workflows/release.yml` can still build everything, MSI included, when run by hand from
the Actions tab; it no longer runs on a pushed tag.

**What the builds are checked for.** Nothing here runs the Windows build; it was compared with
CI's (same files in the installer, same DLLs imported). The Linux `.deb` installs on a clean
Ubuntu 24.04 in Docker and its window draws on a virtual screen (`xvfb-run`).

### Windows, cross-built (`scripts/windows-release.sh`)

Needs, once: `brew install nsis llvm lld ninja` and `cargo install --locked cargo-xwin`. cargo-xwin
downloads Microsoft's C runtime and Windows SDK once (accepting Microsoft's licence for them) to
`~/Library/Caches/cargo-xwin`, and builds for the same target as CI, `x86_64-pc-windows-msvc`, with
clang-cl and lld-link. whisper-rs-sys 0.15 decides what to link by the computer building it, so
on a Mac it asks for its Mac-only `ggml-blas` library: the script gives the link an empty one.
The installer is not code-signed (nor is CI's).

### Linux, in Docker (`scripts/linux-release.sh`)

Ubuntu 24.04 as amd64 (the image of `scripts/linux-ci.Dockerfile`), emulated with Rosetta, with
four jobs so the release link fits in Docker's memory. Two things differ from a Linux machine:
the build output lives in a Docker volume (`handoff-linux-amd64-target`) because linuxdeploy
cannot replace its read-only files in a folder shared from the Mac, and linuxdeploy's AppImage
plugin has its "AI" marker zeroed in its ELF header, without which the emulation will not run it.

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
needs the certificate in the keychain and one of two notarisation logins:

- **An App Store Connect API key** (used since 0.5.1). Create one in App Store Connect → Users and
  Access → Integrations → Team Keys (role Developer is enough) and keep the `.p8` file, its key ID
  and the issuer ID in `~/.config/appstoreconnect/` with an `env` file:

  ```
  ASC_KEY_PATH=/Users/<you>/.config/appstoreconnect/AuthKey_<key ID>.p8
  ASC_KEY_ID=<key ID>
  ASC_ISSUER_ID=<issuer ID>
  ```

  The script reads that file (or `$HANDOFF_NOTARY_ENV`, or the three variables if already set).
  The key does not depend on your Apple ID password and needs no keychain, so it also works from a
  shell that cannot unlock the keychain (as a Claude Code session may not). Make the folder and files
  readable only by you (`chmod 700`, `chmod 600`).
- **A keychain profile**, used when there is no key: store it once, in your own Terminal so the
  password stays out of logs and chats:

  ```
  xcrun notarytool store-credentials handoff --apple-id <your Apple ID email> --team-id <team ID>
  ```

  It asks for an app-specific password (appleid.apple.com → Sign-In and Security). If
  `notarytool` later says "No Keychain password item found for profile: handoff", the stored
  login has gone or this shell cannot read the keychain (seen between 0.5.0 and 0.5.1): store it
  again in your own Terminal, or switch to a key.

Then `scripts/mac-release.sh` leaves a ready DMG in `target/release/bundle/dmg/`, and
`scripts/mac-release.sh x86_64-apple-darwin` one for Intel Macs in
`target/x86_64-apple-darwin/release/bundle/dmg/`; `scripts/release-local.sh` runs both.

Notarisation needs the hardened runtime, which blocks the microphone unless the app asks for it:
`src-tauri/Entitlements.plist` does, for voice notes. Add any new protected resource there.
