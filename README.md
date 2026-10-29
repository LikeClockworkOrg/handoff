# Handoff

Records how you do a task on your computer and writes the handover guide: how long the task
usually takes, and the steps to do it, with screenshots. For the person taking over your work,
and for an AI agent that should be able to follow the same steps later.

Everything stays on your machine. Recording pauses by itself while an app you have excluded is in
front, and you can remove anything from a recording before it is exported.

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
4. **Review.** Check what was captured: remove every screenshot from an app, delete or hide part
   of a screenshot, mark a long gap as a break so it does not count, then press Finish.
5. **Write the guide.** Handoff splits the recording into steps and, with a local model through
   [Ollama](https://ollama.com), writes a sentence for each. Without Ollama the steps get plain
   names. Every title and description can be edited.
6. **Export.** A folder with `guide.md`, `guide.html`, screenshots with the clicks marked in red,
   and `playbook.json` for an AI agent, written wherever you choose.

Read [docs/user-guide.md](docs/user-guide.md) for the walkthrough, and
[docs/export-format.md](docs/export-format.md) for what the recipient gets.

## Status

Milestones M0 to M3 are in: record, pause, stop, exclusions, review (remove an app, delete or
hide parts of screenshots, mark breaks), the Library with durations, step detection, text
recognition, model descriptions through Ollama, redaction of typed secrets, export to Markdown,
HTML and a JSON playbook, a macOS permissions checklist, a global stop shortcut and storage
usage. Still to do: a signed and notarised DMG, Apple Vision OCR, and the first live test on a
Mac. See
[docs/architecture.md](docs/architecture.md) for the design and [docs/prior-art.md](docs/prior-art.md)
for the tools that were considered first.

| Milestone | Contents |
|---|---|
| M0 | Tauri app, SQLite store, capture pipeline, Record and Library screens, exclusions |
| M1 | Review screen: delete frames, purge by app, mark pauses, finalise |
| M2 | OCR, step segmentation, Ollama descriptions, Markdown + JSON export |
| M3 | macOS permissions checklist, typed-text redaction, hide-area tool, HTML export, stop shortcut |
| M4 | Signed DMG, Apple Vision OCR, Windows and Linux polish |

## Installing

Prebuilt installers are attached to each
[release](https://github.com/james-likeclockwork/handoff/releases). To build the macOS installer
yourself, on the Mac:

```sh
git clone https://github.com/james-likeclockwork/handoff.git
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
cargo test --workspace   # Rust tests
npm run check            # Svelte and TypeScript checks
```

On macOS, grant Screen Recording, Accessibility and Input Monitoring when prompted; see
[docs/permissions-macos.md](docs/permissions-macos.md). On Linux, X11 sessions are supported;
Wayland screenshots depend on the compositor's portal and global input hooks are limited.

## Layout

```
crates/capture   screenshots (xcap), active window, global input hook (rdev), exclusion gate
crates/store     SQLite schema, migrations and queries (rusqlite)
crates/analyze   durations, idle gaps, step segmentation, OCR (ocrs), redaction, Ollama prompts
crates/export    guide.md, guide.html, playbook.json, click-annotated screenshots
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
| [docs/architecture.md](docs/architecture.md) | Developers: crates, data model, capture and analysis pipelines |
| [docs/playbook-schema.json](docs/playbook-schema.json) | JSON Schema of `playbook.json` |
| [docs/prior-art.md](docs/prior-art.md) | Tools considered before building this one |

Data lives in the platform app-data folder (`~/Library/Application Support/org.likeclockwork.handoff`
on macOS): `handoff.db` plus `runs/<id>/NNNN.webp` for the screenshots.

## Licence

MIT.
