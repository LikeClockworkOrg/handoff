# Plan: updates

Today every new version is downloaded and installed by hand, and nobody is told one exists. This
plan makes Handoff keep itself up to date, without breaking the promise in
[network.md](network.md) that nothing about the person or their work leaves the computer. It
replaces item 10 of [plan-later.md](plan-later.md) ("check weekly, only tell"), because pilot
testers on old versions are the bigger risk now.

## What the person sees

- **Asked once.** The first time 0.6.0 (or later) opens: "Keep Handoff up to date? Handoff will
  ask GitHub once a day whether there is a new version, and install it when you quit. Nothing
  about you or your work is sent." **Keep up to date** / **Not now**. The answer can be changed in
  Settings → Updates.
- **Settings → Updates:** "Check for updates automatically" (on or off), "Install updates when I
  quit" (on by default), the version and when it last checked, and **Check now**, which works
  even with automatic checks off. Neither works in Offline mode, which says so.
- **When there is one:** it downloads quietly. A line at the bottom of the main window says
  "Handoff 0.6.1 is ready. What's new · Restart now", and the menu bar menu gets **Restart to
  update**. Otherwise it installs at the next quit. Never during a recording: Restart waits
  until the recording stops, and quitting mid-recording does not install.
- **Linux .deb and .rpm** cannot update themselves (the package manager owns the files): they
  only say "Handoff 0.6.1 is out", with a link to the download page. The AppImage updates
  itself.
- **Organisations** can switch updates off for everyone: an `updates` setting in a managed file
  (a configuration profile on macOS, the registry on Windows, `/etc/handoff/policy.json` on Linux)
  hides the question and the settings. They then deploy new versions themselves (the MSI is for
  that).

## How it works

- **The Tauri updater** (`tauri-plugin-updater`). Each release carries, for each platform, an
  update file and its signature: on macOS `Handoff.app.tar.gz`, on Windows the NSIS
  `-setup.exe`, on Linux the AppImage. A small `latest.json` lists the version, the notes, and
  each file's address and signature. The app downloads `latest.json`, and if the version is
  newer it downloads the file, **checks the signature against a public key built into the
  app**, and installs: on macOS it replaces `Handoff.app`, on Windows it runs the installer
  without questions (`installMode: passive`), on Linux it replaces the AppImage.
- **The update key** is separate from Apple's certificate: a minisign key pair made once with
  `npx tauri signer generate`. The public half goes in `tauri.conf.json`; the private half signs
  every release. **If it is lost, installed copies can never update again** (they would need a
  manual reinstall), so it goes in the password manager as well as the repository secrets
  (`TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`) and this Mac's keychain
  for `mac-release.sh`. If it leaks, someone with it and a way into the download path could ship
  an update, so the same care as the Apple certificate.
- **Where it looks:** the public mirror (see [download-page.md](download-page.md)),
  `https://github.com/LikeClockworkOrg/handoff-releases/releases/latest/download/latest.json`.
  The private repository cannot be read by the app any more than by a web page.
  `scripts/mirror-release.sh` writes `latest.json` itself, from the signature files, with the
  mirror's addresses, after uploading everything else, so the app never sees a version whose
  files are not there yet. Pre-releases are never "latest", which leaves room for a beta
  channel later (a second `latest-beta.json`).

### The network promise

The updater has its own HTTP client, so it would be the first connection not made through
`crates/analyze/src/net.rs`. To keep one place that decides:

- The updater is built only by a function in `net.rs`, which refuses in Offline mode or when
  updates are off, and fixes the one address above (its redirect goes to GitHub's file host,
  `release-assets.githubusercontent.com`). The source test that bans HTTP clients elsewhere also
  bans building the updater elsewhere.
- [network.md](network.md) gets a row: GitHub, once a day if updates are on, sends a request
  for `latest.json` (GitHub sees the address it comes from and that it is Handoff, as for any
  download), and then the update file.
- The end-to-end network watch allows those two hosts only during an update check it asks for.
  Organisations that block Handoff's traffic at the firewall lose nothing but updates.

### Per platform

- **macOS.** `mac-release.sh` builds with `createUpdaterArtifacts`, then, after notarising and
  stapling, packs the stapled app as `Handoff_<version>_<arch>.app.tar.gz` and signs it with the
  update key (the one Tauri makes before notarising would lack the ticket). Same Developer ID
  and bundle ID, so the Accessibility, Screen Recording, Microphone and Input Monitoring
  permissions should carry over: **to be checked**, since losing them on every update would be
  worse than no updates. If Handoff is in `/Applications` and the person is not an
  administrator, macOS may ask for an administrator's password: also to be checked.
- **Windows.** CI builds and signs the setup file for updates. Installers the app downloads
  itself carry no download mark, so SmartScreen does not stop them, but unsigned updates are
  still unsigned: Windows code signing (Azure Trusted Signing, about $10 a month) should come
  before Windows goes beyond a preview.
- **Linux.** CI signs the AppImage. `.deb` and `.rpm` builds know they are packages (no
  `APPIMAGE` variable) and only tell.

## Releasing, after this

1. Tag; CI builds Windows and Linux with their update files and signatures (`tauri-action` no
   longer writes `latest.json`).
2. `scripts/mac-release.sh` for both Macs, now also leaving the signed `.app.tar.gz`; upload
   those with the DMGs.
3. Publish. The mirror workflow copies everything and writes `latest.json`. From then on, copies
   with updates on install it within a day.

Everyone on 0.5.0 or earlier has to install 0.6.0 by hand once, from the download page; the
0.5.0 notes and the pilot email should say so.

## Steps

| Step | What | Time |
|---|---|---|
| 1 | Update key (made by you in your own Terminal), secrets, `createUpdaterArtifacts`, `mac-release.sh` packs and signs the notarised app, CI signs Windows and Linux | half a day |
| 2 | `mirror-release.sh` writes `latest.json`; check it with Tauri's own parser | 2 hours |
| 3 | In the app: the plugin through `net.rs`, Settings → Updates, the one-time question, the "ready" line and menu item, install at quit, never mid-recording, Offline mode, the managed off switch, Linux packages only telling | 1 day |
| 4 | Tests: unit tests for the rules (off, offline, recording, packages); a Mac end-to-end that serves a newer test build from this computer, signed with a test key, and checks it installs, restarts, keeps the guides and keeps the permissions; the network watch | 1 day |
| 5 | Ship 0.6.0 by hand, then 0.6.1 as the first real update, on both Macs, and on Windows and Linux when they are tried by hand | half a day |

About three and a half days.

## Decisions for you

1. **Default.** Ask once, recommended. Other choices: on unless switched off (most apps do
   this, but Handoff's promise is "nothing leaves unless you ask"), or off unless switched on
   (few would ever turn it on).
2. **Installing.** Download quietly and install at quit, recommended, or ask before each one.
3. **The update key.** Who holds it, and where its backup lives.
4. **Windows signing** before Windows goes beyond a preview: yes or later.
