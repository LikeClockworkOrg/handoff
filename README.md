# Handoff

Documents a business process by watching you do it: record the process once on your computer
and Handoff writes the step-by-step documentation, with screenshots and how long it usually
takes. For training, audits, a process library, whoever does the work next, and an AI agent
that should be able to follow the same steps. Its page: [likeclockwork.org/handoff](https://likeclockwork.org/handoff/).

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
6. **Write the guide.** Handoff splits the recording into steps and, with a local model, writes
   an instruction for each, naming the control you clicked: Apple's on-device model on Macs with
   Apple Intelligence, or one through [Ollama](https://ollama.com), which Settings suggests for
   your computer's memory. Steps that look like detours (the news, the weather) are folded away
   and left out unless you include them. Without a model the steps get plain names. Everything
   can be edited: move, merge, split, crop, boxes and arrows.
7. **Export.** A folder with `guide.html` (one file, screenshots embedded), `guide.pdf` to
   print or send, `guide.docx` for Word, Confluence, SharePoint and Google Docs, a Notion import,
   `guide.md`, screenshots with the clicks marked, and `playbook.json` for an AI agent. Optionally
   a short **video overview** (`overview.mp4`) that walks through the steps, and all of it in
   your organisation's **branding** (colours, fonts, logo) from Settings.
8. **Hand over.** Record a task several times and Handoff builds one **procedure**: the steps
   always done, the ones done only sometimes and when, and the alternatives. The person taking
   over can **follow** any guide one step at a time in a window beside the work. A **handover
   pack** puts several tasks in one folder, and a **shared library** folder your team already
   syncs makes everyone's guides searchable.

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
recognition with Apple Vision on macOS, input from `/dev/input` on Linux Wayland, and signed,
notarised macOS releases ([docs/releasing.md](docs/releasing.md)).

Since M4: keys typed into password fields are never kept, personal details are blurred in
screenshots automatically, and guides export as PDF, Word (for Confluence, SharePoint and Google
Docs) and a Notion import. Procedures can be corrected, and several tasks go out together as a
handover pack. M5 and M6 ([docs/plan-next.md](docs/plan-next.md)) added scrolling, editing the
guide (move, merge, split, crop, boxes and arrows), questions about what the latest recording did
differently and about waits, procedure versions, and search. Since then: Windows and Linux
privacy (M7), Follow along (M8), the shared library and clips (M9), Apple's on-device model, the
video overview (M10) and branding (M11), each with an end-to-end suite on the installed app
(fourteen suites in all).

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
| M4 | Procedures from several runs with questions, Apple Vision OCR, Linux Wayland input and This desktop panel, release signing and notarisation; still by hand: Linux and Windows testing |
| After M4 | Keys into password fields never kept, personal details blurred in screenshots automatically, PDF export, procedure corrections, handover pack |
| M5 | Scrolling in guides ("Scroll down to …"), editing the guide (move, merge, split, choose the screenshot, box, arrow, crop), Word and Notion exports for Confluence, SharePoint, Google Docs and Notion |
| M6 | Questions about the latest recording, waits and unclear steps; Compare with the procedure; procedure versions and What changed; search across the library |
| M7 | Windows and Linux: password fields recognised (UI Automation, AT-SPI), click targets, Handoff's own windows left out; checked without CI by a Windows type-check and the Linux CI job in Docker. Not yet run by hand on either |
| M8 | Follow along: walk through any exported guide in a window beside the work, moving on by itself if wanted; check a guide by following it, with a report for its author |
| M9 | A shared library from a folder the team syncs; short clips of drags |
| Models | Apple's on-device model as a choice, a model suggested for the computer's memory, a caption comparison of the models ([docs/caption-comparison.md](docs/caption-comparison.md)) |
| Releases | Signed and notarised macOS DMGs (Apple silicon and Intel) built on a Mac ([docs/releasing.md](docs/releasing.md)); a note for pilot testers ([docs/pilot-testers.md](docs/pilot-testers.md)) |
| M10 | Video overview: a short MP4 that walks through a guide, in three lengths, captions from the local model, ffmpeg bundled ([docs/plan-video.md](docs/plan-video.md)) |
| M11 | Branding: saved brands of colours, fonts, logo and words for every export and the Follow window, shared as files ([docs/plan-branding.md](docs/plan-branding.md)) |
| Next | Updates that install themselves ([docs/plan-updates.md](docs/plan-updates.md)), Windows and Linux by hand, clips of hover menus ([docs/plan-later.md](docs/plan-later.md)) |

## Installing

Installers are attached to each [release](https://github.com/LikeClockworkOrg/handoff/releases),
and copied to the public [handoff-releases](https://github.com/LikeClockworkOrg/handoff-releases/releases)
repository, which the download page on [likeclockwork.org/handoff](https://likeclockwork.org/handoff/) reads ([docs/website.md](docs/website.md)).
The macOS DMGs (Apple silicon and Intel) are signed and notarised by Apple and open like any other
app. The Windows (`.exe`, `.msi`) and Linux (`.deb`, `.rpm`, AppImage) installers are previews:
built and unit-tested, not yet tried by hand.

To build the installer yourself, on the platform it is for:

```sh
git clone https://github.com/LikeClockworkOrg/handoff.git
cd handoff
npm install
scripts/fetch-ffmpeg.sh   # the bundled video encoder (needs the GitHub CLI, signed in)
npm run tauri build
```

A DMG you build yourself is not notarised: right-click Handoff and choose Open the first time,
or run `xattr -cr /Applications/Handoff.app`. `scripts/mac-release.sh` builds a notarised one
with a Developer ID certificate ([docs/releasing.md](docs/releasing.md)).

## Building

Requirements: Rust 1.90 or newer, Node 22, and the
[Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your platform. With
[mise](https://mise.jdx.dev) installed, `mise install` in the repo provides Rust and Node.

```sh
npm install
scripts/fetch-ffmpeg.sh  # once: the bundled video encoder, into src-tauri/binaries/
npm run tauri dev        # run the app with hot reload
npm run tauri build      # produce the installer for this platform
scripts/mac-build.sh --install   # macOS: build, sign so permissions survive rebuilds, install
scripts/mac-cohort.sh    # macOS: all fourteen end-to-end suites on the installed app (about 75 minutes)
scripts/mac-release.sh   # macOS: a signed, notarised DMG (add x86_64-apple-darwin for Intel)
scripts/linux-check.sh   # the Linux CI job, in Docker; scripts/windows-check.sh: a Windows type-check
cargo test --workspace   # Rust tests
npm run check            # Svelte and TypeScript checks
scripts/readme-shots.sh  # macOS: screenshots of the real app for the animation (about 6 minutes)
python3 scripts/how-it-works.py   # then rebuild the animation above (docs/how-it-works.svg)
scripts/whats-new-shots.sh  # macOS: screenshots for the What's new animation (about 12 minutes)
python3 scripts/whats-new.py      # then rebuild it (docs/whats-new.svg)
swiftc -O -o /tmp/svg-to-mp4 scripts/svg-to-mp4.swift && /tmp/svg-to-mp4 docs/whats-new.svg whats-new.mp4   # either animation as an MP4
```

On macOS, grant Screen Recording, Accessibility and Input Monitoring when prompted; see
[docs/permissions-macos.md](docs/permissions-macos.md). On Linux with Wayland, Handoff reads the
keyboard and mouse from `/dev/input`: add yourself to the `input` group once
(`sudo usermod -aG input $USER`, then log out and in). Settings → This desktop shows what works
on your desktop.

## Layout

```
crates/capture   screenshots (xcap), active window, input hook (CGEventTap on macOS, rdev or evdev
                 elsewhere), click targets and password fields (accessibility), exclusion gate
crates/store     SQLite schema, migrations and queries (rusqlite)
crates/analyze   durations, idle gaps, step segmentation, OCR (Apple Vision, ocrs), redaction,
                 procedures and guide checks, the models (Ollama, Apple's on-device model)
crates/export    guide.md/.html/.pdf/.docx, Notion zip, playbook.json, marked screenshots and clips,
                 procedures, packs, brands, the video overview, reading a guide back to follow it
src-tauri        Tauri app: commands, menu bar, shortcuts, state; the bundled ffmpeg in binaries/
src              Svelte UI: Record, Library, Review, Procedure, Settings; the note and Follow windows
scripts          builds, releases, the ffmpeg build, CI checks, end-to-end suites, README animations
docs             user guide, export format, architecture, plans, test report, releasing, schemas
```

## Documentation

| Document | For whom |
|---|---|
| [docs/getting-started.md](docs/getting-started.md) | Anyone new: installing, privacy, a model, the first guide (also on likeclockwork.org/handoff) |
| [docs/user-guide.md](docs/user-guide.md) | The person recording: first run, recording, review, guide, export |
| [docs/export-format.md](docs/export-format.md) | Whoever receives the handover folder, human or agent |
| [docs/permissions-macos.md](docs/permissions-macos.md) | macOS grants and how to verify them |
| [docs/network.md](docs/network.md) | Anyone asking what leaves the computer: every connection, how it is enforced and tested, how to check |
| [docs/architecture.md](docs/architecture.md) | Developers: crates, data model, capture and analysis pipelines |
| [docs/releasing.md](docs/releasing.md), [docs/website.md](docs/website.md) | Whoever makes a release or changes the website: building, notarising, the public mirror, the pages on likeclockwork.org |
| [docs/pilot-testers.md](docs/pilot-testers.md) | Pilot testers: installing, permissions, privacy, what to try, reporting |
| [docs/playbook-schema.json](docs/playbook-schema.json), [docs/procedure-schema.json](docs/procedure-schema.json) | JSON Schemas of `playbook.json` for a recording and for a procedure |
| [docs/releasing.md](docs/releasing.md) | Maintainers: versions, the release workflow, notarising on a Mac, the bundled ffmpeg |
| [docs/test-report-mac.md](docs/test-report-mac.md) | What the macOS end-to-end testing found and fixed |
| [docs/caption-comparison.md](docs/caption-comparison.md) | How the local models write the video's captions |
| [docs/third-party.md](docs/third-party.md) | Bundled fonts and ffmpeg, and their licences |
| [docs/plan-later.md](docs/plan-later.md), [plan-video.md](docs/plan-video.md), [plan-branding.md](docs/plan-branding.md) | Plans and decisions, with what was built |
| [docs/prior-art.md](docs/prior-art.md) | Tools considered before building this one |

Data lives in the platform app-data folder (`~/Library/Application Support/org.likeclockwork.handoff`
on macOS) unless you move it, for example to an external drive, from Settings → Storage:
`handoff.db` plus `runs/<id>/NNNN.webp` for the screenshots, `models/` for text recognition and
`brands/` for the brands' logos and imported fonts.
The log is in `~/Library/Logs/org.likeclockwork.handoff/handoff.log`; Settings → Problems sends
a report with it.

## Licence

[Apache License 2.0](LICENSE). Use, change and share Handoff's code, at work too. If you pass on the code or something
built from it, changed or not, you must include the licence and the credit in [NOTICE](NOTICE), for example in your app's
credits, its documentation or a `NOTICE` file of its own.

Versions up to 0.5.1 were released under the MIT licence. The bundled fonts and ffmpeg have their own licences:
[docs/third-party.md](docs/third-party.md).
