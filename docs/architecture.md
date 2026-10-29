# Architecture

## Crates

| Crate | Depends on | Role |
|---|---|---|
| `handoff-store` | rusqlite | Schema, migrations, models, queries. Owns no files, only paths. |
| `handoff-capture` | store (types), xcap, rdev, active-win-pos-rs, image_hasher | Active window poll, global input hub, screenshots, dedupe, exclusion gate, the `Session` worker. |
| `handoff-analyze` | store | Duration statistics. Segmentation, OCR text handling and Ollama prompts arrive in M2. |
| `handoff-export` | store, analyze | Markdown, JSON playbook and HTML writers (M2). |
| `handoff` (src-tauri) | all of the above, tauri | Commands, tray, app state, the `StoreSink` that wires capture into the store and emits status to the UI. |

The library crates never touch the UI, so a CLI can drive them later.

## Data model

```
task      id, name (unique, case-insensitive), created_at, notes
run       id, task_id, started_at, ended_at, paused_ms, status (recording | review | final), notes
pause     id, run_id, started_at, ended_at, reason ("user" | "exclusion:<label>")
frame     id, run_id, ts, path, phash, app, window_title, w, h, trigger (click | window | heartbeat),
          ocr_text, redacted, deleted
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

## UI

Svelte 5 with runes, no router: three tabs today (Record, Library, Settings), Review and Export
to follow. The backend pushes `capture-status` events; the Record screen keeps its own clock
between events so the timer is smooth.

## Platform notes

- **macOS**: Screen Recording (screenshots and window titles), Accessibility and Input
  Monitoring (input hub). See `permissions-macos.md`.
- **Windows**: app names come from the process executable (`OUTLOOK.EXE`); exclusion matching
  strips `.exe` and ignores case.
- **Linux**: X11 works for screenshots, titles and input. On Wayland, xcap goes through the
  desktop portal where available, window titles are not exposed, and the input hook only sees
  Xwayland clients. The UI reports when window tracking is unavailable.
