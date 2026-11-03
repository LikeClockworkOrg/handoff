# Handoff

Records how you do a task on your computer and writes the handover guide: how long the task
usually takes, and the steps to do it, with screenshots. For the person taking over your work,
and for an AI agent that should be able to follow the same steps later.

Everything stays on your machine: Handoff connects to the internet only to download a model you
ask for, and with Offline mode on not even that (see [docs/network.md](docs/network.md)).
Recording pauses by itself while an app you have excluded is in front, and you can remove
anything from a recording before it is exported.

<p align="center">
  <img src="docs/how-it-works.svg" width="880" alt="Screenshots of Handoff in use, in six scenes: recording a task in a supplier portal while Handoff counts screenshots, clicks and keys and names each clicked button; adding a note; a news detour recorded and a payslip window excluded; checking what was captured; the guide written by a local model, with the note as the Why and the detour left out; and the export: screenshots with clicks marked in red and playbook.json for an AI agent.">
</p>

### What's new

Since the animation above: procedures from several recordings, a video overview of each guide,
your organisation's branding on every export, PDF and Word, Follow along, and a shared library.

<p align="center">
  <img src="docs/whats-new.svg" width="880" alt="Screenshots of Handoff in six scenes: three recordings of paying a supplier invoice built into one procedure, with a second approval done only sometimes and two ways of saving the remittance; the procedure exported with a short video overview in three lengths, and frames of that video; a brand with colours, fonts and a logo in Settings and the guide exported in it; the branded PDF beside the web page; the guide followed step by step in a window beside the supplier portal; and guides in a shared folder listed and searched in the Library.">
</p>

## How it works

1. **Record.** Name the task (for example "Monthly supplier invoices"), press Record, do the work
   as usual, press Stop. Handoff keeps screenshots when you click or switch windows, the name of
   the app and window in front, where you clicked, which shortcuts you used and how much you typed.
   What you typed is not kept unless you turn that on in Settings.
2. **Exclude.** In Settings, list apps (Mail, Slack, a password manager) or window titles
   ("payslip") that must never be recorded. While one of them is in front, recording pauses and the
   time is not counted. After recording, the Review screen can also purge everything from an app.
3. **Repeat.** Record the same task name again on another day. The Library then shows
   "usually takes 14 min (9 to 22), 5 runs".
4. **Explain.** While recording, or later on any step, add a note: type it or speak it. Speech
   is turned into text on your computer. Notes carry what screenshots cannot (the reason, the
   rule, what to do when something is wrong) and appear in the guide as **Why**.
5. **Review.** Check what was captured: every app with anything recorded, the window titles that
   will appear in the guide, breaks, and the screenshots. Remove an app, leave out a title,
   delete or hide part of a screenshot. Handoff never records its own window or system prompts.
6. **Write the guide.** Handoff splits the recording into steps and, with a local model through
   [Ollama](https://ollama.com), writes an instruction for each, naming the control you clicked.
   Steps that look like detours (the news, the weather) are folded away and left out unless you
   include them. Without Ollama the steps get plain names. Everything can be edited.
7. **Export.** A folder with `guide.html` (one file, screenshots embedded), `guide.pdf` to
   print or send, `guide.md`, screenshots with the clicks marked in red, and `playbook.json` for
   an AI agent. A **handover pack** puts several tasks in one folder, after an overview of how
   long each takes and how often it is done.

Read [docs/user-guide.md](docs/user-guide.md) for the walkthrough, and
[docs/export-format.md](docs/export-format.md) for what the recipient gets.

## Status

Milestones M0 to M3 are in, and the first live test on a Mac (macOS 27, Apple M4) is done,
with an automated end-to-end cohort in `scripts/mac-cohort.sh` (see
[docs/test-report-mac.md](docs/test-report-mac.md)). That test added: Handoff's own input tap
on macOS, click targets from the accessibility API, notes typed or spoken (Apple's on-device
recognition or Whisper), detour detection, a native macOS look, storage on an external drive,
logging and problem reports. Since then: screenshots cropped to the window being worked in,
a network allowlist with Offline mode and a tested "nothing leaves the computer"
([docs/network.md](docs/network.md)), the menu bar (record, note, pause, stop), and input read
only while recording.

M4 added procedures: one guide from several recordings of a task, with the steps every run
shares, the ones only some runs have and when, and the alternatives, plus questions about what
nobody has explained yet ([docs/plan-procedures.md](docs/plan-procedures.md)). Also text
recognition with Apple Vision on macOS, input from `/dev/input` on Linux Wayland, and releases
that sign and notarise the macOS app once the Apple secrets are set
([docs/releasing.md](docs/releasing.md)).

Since M4: keys typed into password fields are never kept, personal details are blurred in
screenshots automatically, and guides export as PDF, Word (for Confluence, SharePoint and Google
Docs) and a Notion import. Procedures can be corrected, and several tasks go out together as a
handover pack. M5 and M6 ([docs/plan-next.md](docs/plan-next.md)) added scrolling, editing the
guide (move, merge, split, crop, boxes and arrows), questions about what the latest recording did
differently and about waits, procedure versions, and search.

macOS is tested end to end. Windows and Linux build and pass the unit tests in CI but have not
been run by hand; on Linux, Wayland limits what Handoff can see (see
[Platform notes](docs/architecture.md#platform-notes)). See
[docs/architecture.md](docs/architecture.md) for the design and [docs/prior-art.md](docs/prior-art.md)
for the tools that were considered first.

| Milestone | Contents |
|---|---|
| M0 | Tauri app, SQLite store, capture pipeline, Record and Library screens, exclusions |
| M1 | Review screen: delete frames, purge by app, mark pauses, finalise |
| M2 | OCR, step segmentation, Ollama descriptions, Markdown + JSON export |
| M3 | macOS permissions checklist, typed-text redaction, hide-area tool, HTML export, stop shortcut |
| Mac live test | Session-level input tap, click targets, notes and voice, detours, Check → Guide → Export review, storage location, logging and reports, macOS end-to-end cohort |
| Privacy and menu bar | Window-cropped screenshots, network allowlist and Offline mode, menu bar recording and notes, input only while recording |
| M4 | Procedures from several runs with questions, Apple Vision OCR, Linux Wayland input and This desktop panel, release signing and notarisation (needs the Apple secrets); still by hand: Linux and Windows testing |
| After M4 | Keys into password fields never kept, personal details blurred in screenshots automatically, PDF export, procedure corrections, handover pack |
| M5 | Scrolling in guides ("Scroll down to …"), editing the guide (move, merge, split, choose the screenshot, box, arrow, crop), Word and Notion exports for Confluence, SharePoint, Google Docs and Notion; still to do: the notarised release |
| M6 | Questions about the latest recording, waits and unclear steps; Compare with the procedure; procedure versions and What changed; search across the library |
| M7 | Windows and Linux: password fields recognised (UI Automation, AT-SPI), click targets, Handoff's own windows left out; checked without CI by a Windows type-check and the Linux CI job in Docker. Not yet run by hand on either |
| M8 | Follow along: walk through any exported guide in a window beside the work, moving on by itself if wanted; check a guide by following it, with a report for its author |
| M9 | A shared library from a folder the team syncs; short clips of drags |
| M10 | Video overview: a short MP4 that walks through a guide, in three lengths, captions from the local model, ffmpeg bundled ([docs/plan-video.md](docs/plan-video.md)) |
| M11 | Branding: saved brands of colours, fonts, logo and words for every export and the Follow window, shared as files ([docs/plan-branding.md](docs/plan-branding.md)) |
| Next | Update checks, Windows and Linux by hand, clips of hover menus: see [docs/plan-later.md](docs/plan-later.md) |

## Installing

Prebuilt installers are attached to each
[release](https://github.com/LikeClockworkOrg/handoff/releases). To build the macOS installer
yourself, on the Mac:

```sh
git clone https://github.com/LikeClockworkOrg/handoff.git
cd handoff
npm install
npm run tauri build
open target/release/bundle/dmg/
```

The DMG is unsigned for now, so right-click Handoff and choose Open the first time, or run
`xattr -cr /Applications/Handoff.app`. A macOS DMG can only be built on macOS; Linux and
Windows installers are built the same way on their own platform.

## Building

Requirements: Rust 1.90 or newer, Node 22, and the
[Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your platform. With
[mise](https://mise.jdx.dev) installed, `mise install` in the repo provides Rust and Node.

```sh
npm install
npm run tauri dev        # run the app with hot reload
npm run tauri build      # produce the installer for this platform
scripts/mac-build.sh --install   # macOS: build, sign so permissions survive rebuilds, install
scripts/mac-cohort.sh    # macOS: end-to-end cohort on the installed app (about 45 minutes)
cargo test --workspace   # Rust tests
npm run check            # Svelte and TypeScript checks
scripts/readme-shots.sh  # macOS: screenshots of the real app for the animation (about 6 minutes)
python3 scripts/how-it-works.py   # then rebuild the animation above (docs/how-it-works.svg)
scripts/whats-new-shots.sh  # macOS: screenshots for the What's new animation (about 12 minutes)
python3 scripts/whats-new.py      # then rebuild it (docs/whats-new.svg)
```

On macOS, grant Screen Recording, Accessibility and Input Monitoring when prompted; see
[docs/permissions-macos.md](docs/permissions-macos.md). On Linux with Wayland, Handoff reads the
keyboard and mouse from `/dev/input`: add yourself to the `input` group once
(`sudo usermod -aG input $USER`, then log out and in). Settings → This desktop shows what works
on your desktop.

## Layout

```
crates/capture   screenshots (xcap), active window, input hook (CGEventTap on macOS, rdev elsewhere),
                 click targets (accessibility), exclusion gate
crates/store     SQLite schema, migrations and queries (rusqlite)
crates/analyze   durations, idle gaps, step segmentation, OCR (ocrs), redaction, Ollama prompts
crates/export    guide.md, guide.html, guide.pdf, playbook.json, click-annotated screenshots
src-tauri        Tauri app: commands, tray, stop shortcut, state
src              Svelte UI: Record, Library, Review (with the Guide panel), Settings
docs             user guide, export format, architecture, macOS permissions, prior art, playbook schema
```

## Documentation

| Document | For whom |
|---|---|
| [docs/user-guide.md](docs/user-guide.md) | The person recording: first run, recording, review, guide, export |
| [docs/export-format.md](docs/export-format.md) | Whoever receives the handover folder, human or agent |
| [docs/permissions-macos.md](docs/permissions-macos.md) | macOS grants and how to verify them |
| [docs/network.md](docs/network.md) | Anyone asking what leaves the computer: every connection, how it is enforced and tested, how to check |
| [docs/architecture.md](docs/architecture.md) | Developers: crates, data model, capture and analysis pipelines |
| [docs/playbook-schema.json](docs/playbook-schema.json) | JSON Schema of `playbook.json` |
| [docs/prior-art.md](docs/prior-art.md) | Tools considered before building this one |

Data lives in the platform app-data folder (`~/Library/Application Support/org.likeclockwork.handoff`
on macOS) unless you move it, for example to an external drive, from Settings → Storage:
`handoff.db` plus `runs/<id>/NNNN.webp` for the screenshots and `models/` for text recognition.
The log is in `~/Library/Logs/org.likeclockwork.handoff/handoff.log`; Settings → Problems sends
a report with it.

## Licence

MIT.
