# Architecture

## Crates

| Crate | Depends on | Role |
|---|---|---|
| `handoff-store` | rusqlite | Schema, migrations, models, queries. Owns no files, only paths. |
| `handoff-capture` | store (types), xcap, rdev, active-win-pos-rs, image_hasher | Active window poll, global input hub, screenshots, dedupe, exclusion gate, the `Session` worker. |
| `handoff-analyze` | store, ocrs, reqwest, regex | Duration statistics, idle gaps, step segmentation, OCR (ocrs), redaction, Ollama client and prompts. |
| `handoff-export` | store, analyze, imageproc | `guide.md`, `guide.html`, `playbook.json` and click-annotated screenshots; pixelation for the hide tool. |
| `handoff` (src-tauri) | all of the above, tauri | Commands, tray, global stop shortcut, app state, the `StoreSink` that wires capture into the store and emits status to the UI. |

The library crates never touch the UI, so a CLI can drive them later.

## Data model

```
task      id, name (unique, case-insensitive), created_at, notes
run       id, task_id, started_at, ended_at, paused_ms, status (recording | review | final), notes,
          summary, prerequisites (JSON array)        <- written by analysis
pause     id, run_id, started_at, ended_at, reason ("user" | "exclusion:<label>")
frame     id, run_id, ts, path, phash, app, window_title, w, h, trigger (click | window | heartbeat),
          ocr_text, redacted, deleted, mon_x, mon_y, mon_w, mon_h   <- monitor rect for click mapping
event     id, run_id, ts, kind (click | shortcut | keycount | typed | window_change | idle),
          x, y, button, keys, app, window_title, payload (JSON)
exclusion id, scope ("global" | "task:<id>"), kind (app | title_regex), pattern, mode (pause | blur)
step      id, run_id, idx, started_at, ended_at, app, title, description, frame_id, confidence, user_edited
setting   key, value
```

Timestamps are milliseconds since the Unix epoch. Frame images live in
`<data_dir>/runs/<run_id>/NNNN.webp`, the `frame.path` column holds the file name only.
`frame.deleted` is a soft delete; the caller removes the file.

### "Usually takes"

For a task, over runs with `status = final`:
`active_ms = ended_at - started_at - paused_ms`. `paused_ms` is the union of that run's pause
intervals (user pauses and exclusion pauses can overlap and are counted once). The Library shows
median, min and max, plus the 25th and 75th percentile once there are four runs or more.

## Capture pipeline

```
input hub (rdev, one per process) ──┐
window poller (250 ms) ─────────────┼──▶ session worker ──▶ CaptureSink ──▶ store + UI event
heartbeat tick (2 s) ───────────────┘
```

- **Screenshots** are taken on click (120 ms after the press so the UI has reacted, debounced at
  150 ms), on window change, and on the 2 s heartbeat. Heartbeat frames are dropped when their
  16x16 gradient hash is within 10 bits of the last kept frame. Click and window frames are always
  kept so click markers land on a real frame. Images are downscaled to logical pixels and stored
  as lossless WebP.
- **Exclusion gate.** On every window change the app name and title are matched against the
  global rules plus those scoped to the task. A hit opens a pause row with reason
  `exclusion:<label>`, drops all input and frames until the window changes to something allowed,
  then closes the pause. The UI shows the paused state and the label.
- **Keys.** Presses with Ctrl, Alt/Option or Cmd/Super/Win held become `shortcut` events
  (`Cmd+S`). Other presses are counted and flushed as one `keycount` event per burst. With
  `capture_typed_text` on, the burst is stored as a `typed` event with the text, except while
  paused.
- **Crash recovery.** A run still in `recording` at startup is closed with the current time and
  lands in `review`.

## Analysis

`analyze_run` (an async Tauri command) does four things in order and reports progress to the UI:

1. **OCR** every kept frame that has no text yet, with ocrs on a blocking thread. The two model
   files (about 30 MB) are downloaded once into `<data_dir>/models/` from the Settings or Guide
   panel; without them this step is skipped.
2. **Segment** frames and events into steps (`analyze::segment`): a new step starts on a window
   change, after 20 s of nothing, or on a click more than 8 s after the previous click. Steps
   under 3 s with no clicks merge into a neighbour. Each step's representative frame is the click
   frame nearest its midpoint.
3. **Describe** each step with the local model in JSON mode (`llm::prompts`): app, title, click
   count, shortcuts, typed text when enabled, the OCR lines that appeared during the step and an
   excerpt of the final screen. The model is told not to invent values. Without Ollama, a
   template sentence is used instead. User-edited steps survive re-analysis.
4. **Summarise** the guide (two or three sentences plus prerequisites) from the step titles.

## Export

`handoff_export::export` writes `<dest>/<task-slug>-<date>/` with `guide.md`, `playbook.json`
(schema in `docs/playbook-schema.json`) and `images/step-NN.webp`, each step's representative
frame with that step's clicks drawn as red markers. Click positions are mapped from the OS's
global coordinates onto the image through the monitor rectangle stored with the frame.

## UI

Svelte 5 with runes, no router: Record, Library and Settings tabs plus a Review screen (with the
Guide panel for analysis, step editing and export) reached from Record or Library. The backend
pushes `capture-status`, `analyze-progress` and `recording-finished` events; the Record screen
keeps its own clock between events so the timer is smooth.

## Redaction

`analyze::redact` runs over typed text and OCR text at export time: card numbers, 13-digit ID
numbers, emails, phone numbers and the value after labels such as password, PIN, OTP or API key
are replaced with `[redacted]`. A typed burst is masked entirely when the screen just before it
showed a password-style label. The hide tool in Review pixelates a region of the stored frame
and clears its OCR text, so the original never reaches an export.

## Platform notes

- **macOS**: Screen Recording (screenshots and window titles), Accessibility and Input
  Monitoring (input hub). See `permissions-macos.md`.
- **Windows**: app names come from the process executable (`OUTLOOK.EXE`); exclusion matching
  strips `.exe` and ignores case.
- **Linux**: X11 works for screenshots, titles and input. On Wayland, xcap goes through the
  desktop portal where available, window titles are not exposed, and the input hook only sees
  Xwayland clients. The UI reports when window tracking is unavailable.
