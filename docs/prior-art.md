# Prior art

Checked 2026-10-29 before starting Handoff. Nothing found does the "usually takes N minutes,
here is how" angle locally with per-app exclusion, which is why this project exists.

| Tool | What it does well | Why it was not used |
|---|---|---|
| [Screenpipe](https://github.com/mediar-ai/screenpipe) | 24/7 local screen and audio capture, OCR and accessibility tree, SQLite with full-text search, `--ignored-windows` and `--included-windows`, Ollama support, Mac/Windows/Linux | Source-available under the Screenpipe Commercial License; workplace use needs a paid licence. A second daemon to install. No notion of a named task or its duration. |
| [OpenAdapt](https://github.com/OpenAdaptAI/OpenAdapt) | MIT. Records GUI demonstrations (screenshots plus input events) to drive automation; optional Presidio PII scrubbing | Python. Its README calls native desktop backends experimental and browser automation the proven path. Produces automation, not a human guide, and tracks no durations. |
| Scribe, Tango, Guidde | Click-through capture turned into step-by-step guides with screenshots | Closed, cloud-hosted, no local model, no duration statistics, limited exclusion controls. |
| Loom, Snagit | Screen video and annotated screenshots | Manual authoring, no step extraction, no durations. |

## Libraries reused

| Crate | Role | Note |
|---|---|---|
| `xcap` 0.9 | Screenshots per monitor and window on macOS, Windows, Linux X11 (Wayland partial) | Updated 2026-08. Edition 2024, so Rust 1.85+. |
| `rustdesk-org/rdev` (git) | Global mouse and keyboard listener | The crates.io `rdev` 0.5.3 has been unmaintained since 2023; RustDesk's fork is active. On macOS it silently receives nothing without Accessibility and Input Monitoring permission. |
| `active-win-pos-rs` 0.11 | Active window title, app name and rect | Needs Screen Recording permission on macOS for titles. |
| `tauri-plugin-macos-permissions` 2.3 | Check and request Accessibility and Screen Recording | Returns true on other platforms. |
| `image_hasher` 3 | Perceptual hash for dropping duplicate heartbeat frames | |
| `rusqlite` 0.41 bundled | Local store | |
| `ocrs` + `rten` | OCR on Windows and Linux | Apple Vision on macOS. |
