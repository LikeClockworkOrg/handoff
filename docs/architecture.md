# Architecture

## Crates

| Crate | Depends on | Role |
|---|---|---|
| `handoff-store` | rusqlite | Schema, migrations, models, queries. Owns no files, only paths. |
| `handoff-capture` | store (types), xcap, rdev (Windows, Linux), active-win-pos-rs, image_hasher | Active window poll, global input hub (its own CGEventTap on macOS), click targets, screenshots, dedupe, exclusion gate, the `Session` worker. |
| `handoff-analyze` | store, ocrs, objc2-vision (macOS), reqwest, regex | Duration statistics, idle gaps, step segmentation, OCR (Apple Vision on macOS, ocrs elsewhere), redaction, the model engine (Ollama, or Apple's on-device model through a Swift bridge on Apple silicon) and prompts. |
| `handoff-export` | store, analyze, imageproc, krilla | `guide.md`, `guide.html`, `guide.pdf`, `playbook.json` and click-annotated screenshots; pixelation for the hide tool. |
| `handoff` (src-tauri) | all of the above, tauri | Commands, the menu bar (`tray.rs`), global shortcuts, app state, the `StoreSink` that wires capture into the store and emits status to the UI and the menu bar. |

The library crates never touch the UI, so a CLI can drive them later.

## Data model

```
task      id, name (unique, case-insensitive), created_at, notes
run       id, task_id, started_at, ended_at, paused_ms, status (recording | review | final), notes,
          summary, prerequisites (JSON array)        <- written by analysis
pause     id, run_id, started_at, ended_at, reason ("user" | "exclusion:<label>")
frame     id, run_id, ts, path, phash, app, window_title, w, h, trigger (click | window | heartbeat),
          ocr_text, redacted, deleted, mon_x, mon_y, mon_w, mon_h   <- screen area shown, for click mapping
event     id, run_id, ts, kind (click | shortcut | keycount | typed | window_change | idle),
          x, y, button, keys, app, window_title, payload (JSON)
exclusion id, scope ("global" | "task:<id>"), kind (app | title_regex), pattern, mode (pause | blur)
frame_mask id, frame_id, x, y, w, h, what, active   <- areas to blur in exports, found by OCR
step      id, run_id, idx, started_at, ended_at, app, title, description, frame_id, confidence, user_edited
note      id, run_id, created_at, start_ts, end_ts, text, source (typed | voice)
procedure task_id, built_at, json                   <- the last built procedure, cached
question_skip  task_id, key
procedure_fix  id, task_id, created_at, json        <- the person's corrections, replayed on rebuild
setting   key, value
```

Timestamps are milliseconds since the Unix epoch.

### Data folder

`src-tauri/src/storage.rs` decides where the store lives: `$HANDOFF_DATA_DIR` for this process
if set (tests, second profiles), else the folder named in `storage-location.json` in the
platform app-data folder, else the app-data folder itself. A chosen folder that is missing (a
drive not connected) falls back to the app-data folder with recording refused. Moving copies
the database with `VACUUM INTO` and the `runs/` and `models/` trees, checks the copy (run count
and file count), writes the pointer with a `cleanup` entry and restarts; the next start deletes
Handoff's own files from the old folder only after the new one has opened.
 Frame images live in
`<data_dir>/runs/<run_id>/NNNN.webp`, the `frame.path` column holds the file name only.
`frame.deleted` is a soft delete; the caller removes the file.

### "Usually takes"

For a task, over runs with `status = final`:
`active_ms = ended_at - started_at - paused_ms`. `paused_ms` is the union of that run's pause
intervals (user pauses and exclusion pauses can overlap and are counted once). The Library shows
median, min and max, plus the 25th and 75th percentile once there are four runs or more.

## Capture pipeline

```
input hub (one per process) ────────┐
window poller (250 ms) ─────────────┼──▶ session worker ──▶ CaptureSink ──▶ store + UI event
heartbeat tick (2 s) ───────────────┘
```

- **Input hook.** On macOS the hub is Handoff's own listen-only `CGEventTap` at the session
  level (`capture::input`, `kCGSessionEventTap`), added to the main run loop. The rdev fork it
  replaced taps at the HID level, where hardware input arrives; keystrokes posted by
  automation, accessibility and remote-control tools enter at the session level and never
  reached it (mouse events posted at HID did, which hid the gap until the first live test). The
  session tap sees both, reads each event's own position and modifier flags (nothing tracked
  between events), re-enables itself if macOS switches it off after a slow callback, and is
  created again every 2 s until Input Monitoring is granted, so no restart is needed. Key names
  still come from rdev's macOS key-code table. Windows and Linux keep `rdev::listen`. The
  `keytap` crate was not needed.
- **Input is read only while recording.** The hook is not installed at launch. A recording's
  `input::subscribe()` returns a `Subscription`; while one exists, or for 20 s after Settings
  opens (`input::check_for`, so it can show "Input hook verified"), events are read. At every
  other time nothing is: on macOS the tap is switched off (`CGEventTapEnable(false)`), so the
  system delivers nothing; `rdev::listen` cannot be stopped once started, so on Windows and
  Linux each event is dropped in the callback unread and uncounted. The shortcut watcher in
  `shortcut.rs` subscribes per recording too.
- **Scrolling** comes from the same hooks (the tap's scroll-wheel events in points; rdev's
  `Wheel` and evdev's `REL_WHEEL`/`REL_HWHEEL` in notches of 40 points). The session joins a
  scroll into one `scroll` event (direction, distance) once it pauses for 700 ms or a click, key
  or window change comes; under 40 points it is a nudge and dropped. A frame is taken where the
  scroll stopped. Exports pair each scroll with the next click in the step
  (`export::scrolls_in`): "Scroll down to “Confirm payment”".
- **Drags** come from the tap's left-mouse-dragged and left-up events (rdev: moves with the left
  button down, and its release; evdev gives no pointer moves, so none on Wayland). A press that
  moves 40 points becomes a drag: the session takes a `clip` frame every 200 ms (at most 20, no
  duplicate check) and, on release, keeps one `drag` event (from, to, length). Migration 10 lets
  the frame table hold the `clip` trigger: SQLite cannot alter a CHECK constraint, so the stored
  schema is edited in place as SQLite documents for a change no row breaks, after copying the
  database (`handoff-before-migration-10-v<N>.db`) and followed by an integrity check. On export,
  a step's first drag with three or more clip frames becomes `images/step-NN-clip.gif`
  (`annotate::write_clip`: blurred like other screenshots, at most 800 px wide, looping).
- **Screenshots** are taken on click (120 ms after the press so the UI has reacted, debounced at
  150 ms), on window change, and on the 2 s heartbeat. Heartbeat frames are dropped when their
  16x16 gradient hash is within 10 bits of the last kept frame. Click and window frames are always
  kept so click markers land on a real frame. Images are downscaled to logical pixels and stored
  as lossless WebP.
- **Frames show the window being worked in**, not the whole display: the clicked monitor is
  captured and cropped to the front window's rectangle (`Session::frame_area`), so
  the desktop, other apps and their file names stay out of frames, OCR and exports. A click
  outside that window (a menu, a popover) widens the crop by 320x160 points around the click so
  its marker lands on the image. The frame stores the area it shows in `mon_*`, so click mapping
  is unchanged. When the frame is exactly the window, the desktop showing through its rounded
  corners (16 pt on macOS, 8 px on Windows 11) is made transparent (`screen::round_corners`).
  Settings → Screenshots → **Keep the whole screen** turns cropping off, and it is off by itself
  where window sizes are unknown (Wayland).
- **Keys into password fields are never kept.** The window poller asks the accessibility API
  whether the focused control is a secure text field (role or subrole `AXSecureTextField`;
  `target::password_field_focused`, reading only the role), and every key event asks again
  first, so the keys right after the field is clicked are dropped too. While it is, keys are not
  counted, typed or turned into shortcuts. Screenshots (dots only), clicks and time carry on:
  signing in is a step. On Windows the check is UI Automation's `IsPassword` on the focused
  element; on Linux, the accessibility bus (AT-SPI): a listener follows focus changes while
  input is read and keeps whether the focused control has the role password text. Where the bus
  is missing, `target::password_fields_recognised` is false and the session keeps no typed text
  at all (`SessionConfig::password_fields_recognised`).
- **A click re-checks the front window** (`SessionConfig::window_probe`) after its 120 ms delay:
  the window poller may not have seen the click bring another window forward yet. A click that
  lands in an excluded window or in Handoff is dropped, and an allowed click is credited to the
  window it landed in.
- **Handoff's own window is left out of captures while recording** (`set_content_protected`:
  `NSWindow.sharingType = none` on macOS, `WDA_EXCLUDEFROMCAPTURE` on Windows, nothing on Linux),
  so it never shows behind the work. `HANDOFF_SHOW_IN_CAPTURE=1` keeps it visible, for
  `scripts/readme-shots.sh`.
- **Exclusion picker.** Settings offers app names for new exclusions from
  `capture::window::running_apps` (on macOS the regular apps from `NSWorkspace`, whose names
  equal the window owner names the gate compares against; elsewhere the owners of xcap's window
  list) and from `Store::recent_apps` (apps seen in any frame, newest first), so a rule is
  spelled the way capture reports the app.
- **Ignored apps.** Handoff's own window and the system's permission, password and lock-screen
  prompts (`capture::exclusions::is_ignored_app`) are never captured: no frames, events or window
  changes while one is in front. Unlike an exclusion the clock keeps running and no pause is
  logged, because answering a prompt mid-task is part of the task's time.
- **Click targets.** At each click the session asks the accessibility API for the element under
  the pointer (`capture::target`, `AXUIElementCopyElementAtPosition` with a 0.25 s timeout) and
  stores its role and label in the click event's payload: `button "Download remittance"`. Text
  fields are named by their label or placeholder, never their value. Analysis prefers this to
  the OCR text under the click; the playbook carries it as `target`.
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

1. **OCR** every kept frame that has no text yet, on a blocking thread. On macOS with Apple's
   Vision framework (`VNRecognizeTextRequest`, accurate level, language correction), on the Mac
   and with nothing to download; its pieces of text are joined into lines, those whose middles
   are within half a line's height sharing one, so table rows read as rows. It reads interface
   text far better than ocrs did on the same screens. Elsewhere with ocrs, whose two model files
   (about 30 MB) are downloaded once into `<data_dir>/models/` from the Settings or Guide panel;
   without them this step is skipped.
2. **Segment** frames and events into steps (`analyze::segment`): a new step starts on a window
   change, after 20 s of nothing, or on a click more than 8 s after the previous click. Steps
   under 3 s with no clicks merge into a neighbour in the same app; a glance at another app
   joins a neighbour only when it carries no keys or shortcuts (they would be credited to the
   wrong app), and then contributes only its time. Each step's representative frame is the
   click frame nearest its midpoint. For each click, the label of the control (or, failing
   that, the OCR of a small crop around the click) is passed to the model.
3. **Describe** each step with the local model in JSON mode (`llm::prompts`): app, title, click
   count, shortcuts, typed text when enabled, the OCR lines that appeared during the step and an
   excerpt of the final screen. The model is told to write instructions using only names from
   that material, and `prompts::grounded` rejects a reply that names a capitalised word or a
   number the material does not contain; that step gets the template sentence instead, as it
   does without Ollama. User-edited steps survive re-analysis.
   A step is a **detour** when two of three judges say so: the model asked to list the detours
   in the whole run, the model asked about every step in turn (both at temperature 0, shown
   each step's app, window and title with any "for …" purpose cut off, since the writer knew
   the task and tends to tie every step to it: "Check system settings for invoice
   preferences" kept that detour in on qwen3:8b), and the run's shape (a window appearing
   nowhere else in the run, under 20 s, echoing nothing of the task name). When two-of-three would leave out more than two thirds of the run, all three
   must agree. No note may cover the step. Without a model, the shape alone decides. Detours are
   stored with `detour = 1` and left out of the export and summary unless `keep` says
   otherwise.
4. **Summarise** the guide (two or three sentences plus prerequisites) from the included step
   titles and the person's notes.

### Notes

A `note` row is the person's context about a span of a run (`start_ts..end_ts`): a moment
during recording, or the span of the steps selected afterwards. Notes are anchored to time,
not step rows, so they survive re-analysis. Each step's prompt gets the notes covering it, told
that they outrank the screen; notes count as grounding material; the export shows them per
step as "Why" and in `playbook.json` (`steps[].notes` and top-level `notes`).

Voice notes (`src-tauri/src/voice.rs`) are recorded with `cpal` on their own thread, resampled
to 16 kHz mono and transcribed either by Apple's Speech framework (`SFSpeechURLRecognitionRequest`
with `requiresOnDeviceRecognition`, macOS only) or by whisper.cpp (`whisper-rs`, model
`ggml-base.bin` downloaded once into `models/`). The audio exists in memory and, for Apple's
recogniser, briefly as a temporary WAV; only the text is stored. The transcript comes back to
the composer for correction before it is saved.

### Models

Guides are written by an `llm::engine::Engine`: an Ollama model, or Apple's on-device model.
`engine::choose` takes the one chosen in Settings (`model` setting; `apple-on-device` for Apple's)
when it is there, else an installed Ollama model, else Apple's where the Mac has it. Apple's model
is reached through a small Swift bridge (`crates/analyze/swift/AppleModel.swift`, three C
functions over FoundationModels' `SystemLanguageModel` and `LanguageModelSession`), compiled by
`crates/analyze/build.rs` only for Apple silicon with an SDK that has the framework, which turns
on the `apple_model` cfg. The framework is imported `@_weakLinked`, so every program linking the
bridge loads it weakly and opens on macOS 12 to 25; builds link for macOS 12
(`.cargo/config.toml`) so the Swift runtime comes from `/usr/lib/swift`. Each request runs on its
own thread; prompts are cut to 9,000 characters for its smaller context, and the JSON is taken
from the reply. Its availability (available, not eligible, Apple Intelligence off, not ready)
comes from `SystemLanguageModel.default.availability`. Nothing it does touches the network.

`llm::catalog::recommend` suggests a model from the computer's memory (`memory_bytes`: sysctl on
macOS, `/proc/meminfo` on Linux, `GlobalMemoryStatusEx` on Windows) and whether Apple's model is
there: Apple's below 16 GB when available, else 3B below 8 GB, 4B below 16, 8B below 32, 14B
from 32. Settings shows it as "Suggested for this computer", with Use or Download.

## Export

`handoff_export::export` writes `<dest>/<task-slug>-<date>/` with `guide.md`, `playbook.json`
(schema in `docs/playbook-schema.json`) and `images/step-NN.webp`, each step's representative
frame with that step's clicks drawn as red markers. Click positions are mapped from the OS's
global coordinates onto the image through the screen area stored with the frame, which
`playbook.json` also gives per step as `image_area`.

A step the person edited (`user_edited`) is kept when the guide is written again: a new step
that mostly covers its time is dropped, and the rest go in time order around the edited steps,
which keep their order (`Store::replace_steps`). Moving swaps two steps' `idx`; merging and
splitting change their times; another screenshot sets `frame_id`. What is drawn on a screenshot
is `step.markup` (migration 0007): a crop and boxes or arrows in the frame's pixels, drawn after
blurring and click markers (`annotate::apply_markup`); `playbook.json` shifts click positions and
`image_area` to the crop.

`guide.pdf` is laid out from the exported `guide.md` and `images/` (`export::pdf`), so it says
exactly what the Markdown says and carries the same blurring: A4, Noto Sans embedded and subset
(`crates/export/fonts`, SIL OFL), screenshots as JPEG at most 1600 px wide and 255 pt tall so two
steps fit on a page and a step heading stays with its screenshot, a bookmark per heading, the task name and page number in the
footer. The renderer understands only the Markdown the exporters write. `guide.docx`
(`export::docx`) is written from the same blocks as plain WordprocessingML in a zip: Heading 1 to 3
styles, a shaded Note style, screenshots as JPEG drawings at most 6.5 by 4 inches; nothing but
`zip` is needed. `guide-for-notion.zip` is `guide.md` with the images it uses.

### Procedures

`analyze::procedure` builds one procedure from a task's runs (plan and phases in
`docs/plan-procedures.md`). Each run step gets a signature of what stays the same between runs:
the app, the window title's words without numbers or ids, the clicked controls' words and the
shortcuts, and the words of its title and description. Similarity is a weighted Jaccard over
those (different apps never match). Runs are aligned one after another, most recent first,
against the columns built so far, maximising total similarity with gaps free and pairs allowed
from 0.4 (Needleman–Wunsch). A column in every run is core, otherwise conditional; between two
core columns, conditional ones with disjoint runs that together cover all runs become a group of
alternatives, put together where the most common one was. Each step keeps its runs, member steps,
median duration, notes and the most recent member's screenshot.

`build_procedure` gathers every finished run with a written guide (window titles from the step
frames, click targets and shortcuts from the events in the step, notes covering the step), builds
the procedure, and has the local model word each step from up to four of its runs
(`PROCEDURE_STEP_SYSTEM`); the wording passes the same grounding check as run steps, and a
condition is kept only when everything specific in it is in the step's notes. The result is
cached as JSON in `procedure` (migration 0004) and rebuilt on request; the Procedure screen says
when runs were added since. Questions (`procedure::questions`) are computed from it: alternatives
first, then conditional steps, each without a note; an answer is stored as a note over the run
step's span (`answer_question`) and the question key in `question_skip`. A span note covers a step
only when it overlaps it by more than a shared boundary (`Note::covers`).

Questions also come from the runs themselves: each run step carries the model's confidence (below
0.5 when its `why_clear` answer was false and no note explains the step) and its longest wait (1
to 5 minutes without input, attributed to the step the wait began in). A procedure step is
`unclear` when every rated member is, and keeps its longest member `wait` from one minute. The
latest run is compared with the rest: a conditional step every other run has (from three runs)
asks "you did not … on purpose?", one only the latest has asks whether it is part of the task now.
Order: those, alternatives, conditions, waits, purposes; at most five. Review's Export step offers
**Compare with the procedure** for a run the procedure was not built from, which rebuilds it.

Each build whose steps differ from the last kept version (titles, kinds, members) is kept in
`procedure_version` (migration 0008, twenty per task). `procedure::changes` compares two: steps
match when they share a run step, else by title; the rest are added or removed, and a matched
step whose kind changed is now always, now sometimes, or now one of several ways.

Corrections (`procedure::Fix`, table `procedure_fix`, migration 0006) are operations on run step
ids: `merge` two procedure steps (only when no run has both), `move` one run step to the step
holding another (or to a step of its own), `exclude_run`. Excluded runs are left out before
alignment (they still count for the task's usual duration); merges and moves are replayed on the
aligned columns in the order they were made, before kinds and alternatives are worked out, and
one that no longer applies (a run deleted, a run that now has both steps) is skipped, so a new
recording never undoes them. `correct_procedure` and `undo_correction` rebuild; a step whose run
steps are exactly those of a step in the previous written procedure keeps its wording, so only
changed steps go to the model.

`handoff_export::procedure` writes `<task>-procedure-<date>/` with `guide.md`, `guide.html`,
`playbook.json` (`docs/procedure-schema.json`) and a screenshot per step with its clicks marked.

## UI

Svelte 5 with runes, no router: Record, Library and Settings tabs plus a Review screen reached
from Record or Library. Review runs in three stages, Check (apps with any captured data, window
titles that reach the guide, breaks, screenshots with delete and hide-area), Guide (the `Steps`
component: readiness, writing, step editing) and Export (export plus "count this run"), with
one primary action per stage in a sticky action bar. Destructive actions share
`ConfirmButton` (arm, then confirm; disarms after 4 s or on blur). `StorageNotice` re-checks
the data folder on window focus. The backend pushes `capture-status`, `analyze-progress`,
`model-pull-progress` and `recording-finished` events; the Record screen keeps its own clock
between events so the timer is smooth.

**Menu bar.** `tray.rs` builds the tray menu from the recording's state (idle: recent tasks,
New task…, Open, Settings; recording: status, Add a note…, Pause/Resume, Stop, Stop and review)
and rebuilds it only when that state changes (`StoreSink::status` calls `tray::on_status`). The
icon is a template image when idle or paused and red while recording (`scripts/tray-icons.py`
draws them); on macOS a one-second ticker puts the active time beside it. Starting from the menu
goes through the same `start_task` as the Record button and emits `recording-started`, so the
window follows. The note window is a second webview (`index.html?view=note`, `NoteWindow.svelte`)
with content protection like the main window; `add_note_now` emits `note-added` so the Record
screen's count includes it. Global shortcuts: Cmd/Ctrl+Shift+R stops, Control+Option+N
(Ctrl+Alt+N) opens the note window; Cmd+Shift+N was avoided because Finder and browsers use it.
The note window is loaded hidden when a recording starts (a new webview takes a second or two)
and hidden again on save; when it closes, the app that was in front gets the focus back.

macOS has a quirk here: after a menu bar menu has been open (tray-icon runs it inside the
status item's click), the app's Carbon hot keys stop arriving until the app is next activated;
registering them again does not help. Activating Handoff to wake them closes the menu while it is
open (0.3.0's menu vanished on every click) and is refused in the background once it has closed,
so Handoff does not try. Instead `shortcut.rs` watches the input tap for the two shortcuts and
acts when the hot key has not arrived within 250 ms; a note window opened that way says "Click in
the box to type", because macOS only gives the keyboard to an app on input delivered to it. That
click reaches the box (`accept_first_mouse`), and when it makes Handoff active
(`NSApplicationDidBecomeActiveNotification`) `focus_note` makes the note's web view the window's
first responder, without which the typing went nowhere. Clicks on Handoff itself (its icon, menu and
windows) are found with `AXUIElementGetPid` at the click point and never recorded.
On Linux the tray needs an AppIndicator host (GNOME needs an extension) and has no title text.

The look follows a native macOS utility: the system font, grouped lists, Mac-sized push buttons
and a segmented tab control. The accent comes from `NSColor.controlAccentColor` through the
`system_accent` command, so buttons match the native checkboxes and focus rings.

## Following a guide

`export::follow::read_guide` reads an export folder's `playbook.json` (a run's or a procedure's;
a pack's `pack.json` lists its guides) into pages: one step each, or for a procedure, a group of
alternatives as one page of choices. Procedure playbooks carry each step's click targets and
window title for this. The follow window (`index.html?view=follow`, always on top, content
protected) shows one page; `follow_page` brings the step's app to the front by name, else the
last app worked in. With **Move on by itself** on, a thread holds an input subscription (so input
is read only then), names each click's control (`target_at`) and watches the window in front,
and `next_started` turns to the next page whose step that starts: a click on one of its controls,
or its window (same app, two thirds of the title's words, numbers left out). It may pass over
steps done only sometimes, never over one done every time, and never goes back.

A run made with **Record while I follow** is linked to the guide's folder in `run_follow`
(migration 0009). `analyze::check::compare` treats the guide's steps as one run and the
follower's as another and builds a procedure of the two: a step only in the guide is not done
(unless it is only sometimes done or one of several ways), a step only in the follower's run is
added, and a shared step that took more than three times as long, and a minute longer, is slow.
`export::follow::check_report` writes it up. These runs are left out of the task's procedure.

## Video overview

`export::video` (docs/plan-video.md) makes `overview.mp4` from an exported folder, read with
`follow::read_guide`, which also returns each step's click points (a procedure's playbook now
carries them too) and clip. `timeline::plan` decides the shots at a `Length`: an opening card,
2.2 to 4.5 s a step by caption length, a closing card; Standard at most 90 s (sometimes-steps
dropped first, then every step shortened to whole frames), Short always without sometimes-steps,
1.8 to 3 s a step and at most 45 s, Full without a limit. `video::estimate` gives the length and
steps before making, for the panel. `frames::render` draws 1280×720 frames at 30 a second: the screenshot
fitted above a caption band, the camera easing from the whole picture to the first click (at most
2×, and not past 1.25× the screenshot's own pixels), a drag's GIF played in its place, 300 ms
cross-fades; a frame is drawn again only when the camera moves. `encode::Encoder` takes the
frames; `encode::Ffmpeg` pipes them as raw RGBA to the bundled ffmpeg (Tauri `externalBin`,
`handoff-ffmpeg` beside the app's executable, so the Linux packages' `/usr/bin` copy cannot clash
with a system ffmpeg), which writes H.264 to a `.part` file renamed when complete.
`captions`: a title of up to seven words is the caption as it is (a real run showed the model's
rewrite of short titles was worse than the titles); longer titles go to the model to shorten,
checked (one sentence, at most nine words, numbers and names only from the step's own text,
quotation marks dropped), with the title, up to twelve words, as the fallback. The model call is
in `src-tauri/src/commands/video.rs`, one call per 40 long titles, none when all are short. `video::show_in_html` adds the video
under `guide.html`'s heading.

The ffmpeg binaries are built by `scripts/build-ffmpeg.sh` (ffmpeg and x264 from signed or
checksummed sources, everything off but rawvideo in, libx264, the mp4 muxer and the file, pipe and
fd protocols) and kept on the release `ffmpeg-<version>` of the public repository
`LikeClockworkOrg/handoff-ffmpeg`, with their sources;
`scripts/fetch-ffmpeg.sh` puts the one for a target in `src-tauri/binaries/` and checks its sum.

## Branding

`export::brand::Brand` (docs/plan-branding.md) holds a brand's colours, fonts (a bundled family's
id or an imported file's path), logo, organisation and footer, every part optional: unset parts
leave each export exactly as before, which `brand_tests::the_default_brand_exports_as_before`
pins. `ExportInput`, `ProcedureInput`, `write_pack` and `write_check_report` take one; `export`
writes it into the folder (`Brand::write_into`: `brand.json` and `images/logo.png`). The writers
take their colours and fonts from it: `html::style` appends CSS variables, a dark-mode accent and
`@font-face` rules to the unchanged stylesheet; `pdf::Palette` and `Fonts::load(brand)` (font
bytes kept for the program's life, as krilla's measuring needs `'static`); `docx::styles` edits
the style XML; the Markdown starts with `![Logo](images/logo.png)`, which the PDF and Word file
draw small (`Block::Logo`). The video (`frames::Fonts::of`) and the Follow window
(`follow::GuideBrand`) read `brand.json` back. Presets are rows of the `brand` table (migration
11) with settings as JSON; `src-tauri/src/commands/brand.rs` copies a preset's logo and imported
fonts into `brands/<id>/`, resolves the brand for an export (chosen, else the `brand` setting,
else Handoff's), and reads and writes `.handoff-brand` files (`Brand::to_file`/`from_file`: the
settings with the logo and fonts embedded as base64, file names checked on the way in).

## Shared library

The `shared_library` setting names a folder. `export::follow::list_shared` walks it four levels
deep for export folders (a `playbook.json`) and packs (a `pack.json`, whose own guides are not
listed again), passing over files that do not parse yet (still syncing); `search_guide` looks for
every word of a query in each step's title, instruction, notes and screen text. The folder is
added to the asset scope so followed guides show their screenshots. Export dialogs start there
(`chooseExportFolder`).

## Search

`Store::search` looks for every word of the query (case-insensitive `LIKE`, `%` and `_`
escaped) in task names, step titles with descriptions, notes, and screen text (one hit per run,
its first matching screenshot), at most 30 of each, most recent runs first. The data is local
and small, so no full-text index is kept. The `search` command cuts a snippet around the first
word found and redacts it like an export.

## Redaction

`analyze::redact` replaces card numbers, 13-digit ID numbers, emails, phone numbers and the
value after labels such as password, PIN, OTP or API key with `[redacted]`. A typed burst is
masked entirely when the screen just before it showed a password-style label. It runs at three
points:

- **Before the model:** typed text and OCR text are redacted before they go into a prompt, so
  the model cannot repeat a secret into a step.
- **On export:** typed text (a step's bursts typed less than 3 s apart are joined first, so a
  secret split across bursts is still recognised), OCR text, and every model-written field
  (titles, descriptions, summary, prerequisites). Raw `events[]` in the playbook carry no typed
  text. The recorder's notes are exported as written.
- **In screenshots:** OCR returns each line's box (Vision's bounding boxes on macOS, ocrs's line
  rectangles elsewhere). When the guide is written, every line that `redact::sensitive` names
  (email address, card number, ID or phone number, password or code, web address with a query,
  long code) becomes a `frame_mask` row, padded by 4 pixels. Exports pixelate the active masks
  of each image before the click markers are drawn, in the run export and the procedure export;
  the recording is untouched, and Review's **Show** sets `active = 0`. Card numbers must pass
  the Luhn check, so dates and order numbers are not called cards.
- **At capture:** a typing burst ends only after a second without keys, so text typed in one go
  is stored whole.

The hide tool in Review pixelates a region of the stored frame and clears its OCR text, so the
original never reaches an export.

## Logging and problem reports

`src-tauri/src/logging.rs` sends tracing output to the terminal and to `handoff.log` in the
platform log folder (`~/Library/Logs/org.likeclockwork.handoff` on macOS; with
`HANDOFF_DATA_DIR` set, its `logs/` folder), rotated to `handoff.log.1` past 5 MB. `RUST_LOG`
sets the level. A panic hook writes the panic and a backtrace to the log and leaves a
`last-crash` marker; the Record tab then offers a report. Errors in the window are forwarded by
`log_ui_error`. Log lines carry run and step numbers, folders and errors, never screenshots,
typed text, window titles, task names or model-written step text.

A problem report (`commands/report.rs`) is the user's description, the system details shown on
the Report screen and, if ticked, the last 200 log lines. It is saved as
`report-<time>.txt` next to the log and opened as a `mailto:` message to the support address in
the user's own mail app; Handoff makes no network request of its own.

## Platform notes

- **macOS**: Screen Recording (screenshots and window titles), Accessibility and Input
  Monitoring (input hub). See `permissions-macos.md`.
- **Windows**: app names come from the process executable (`OUTLOOK.EXE`); exclusion matching
  strips `.exe` and ignores case. Click targets, password fields and Handoff's own windows come
  from UI Automation (the `uiautomation` crate): the element at the point (its control type and
  name, never its value), the focused element's `IsPassword`, and the element's process.
  `scripts/windows-check.sh` type-checks the app for Windows on a Mac with MinGW; CI builds and
  tests it; it has not been run by hand yet.
- **Linux**: X11 works for screenshots, titles and input. Password fields and click targets come
  from the accessibility bus (AT-SPI, the `atspi` crate): focus changes for password fields;
  for a click, the focused app's active window is asked for the control at the point, down to
  the deepest one, which works where the toolkit answers in screen coordinates (X11; most do not
  on Wayland). Handoff turns the session's accessibility on when it connects, as screen readers
  do. `scripts/linux-check.sh` runs the Linux CI job in Docker on a Mac. On Wayland:
  - window tracking (the app and title in front, so exclusions and frame cropping) works on KDE
    Plasma (KWin) and Hyprland through active-win-pos-rs, not on GNOME; Settings warns that
    exclusions cannot pause a recording where it is missing (`window::desktop`);
  - input is read from the input devices (`/dev/input`, the `evdev` crate) instead of the X11
    hook, which sees only XWayland clients. That needs the user in the `input` group; Settings
    says how when it is not. Devices are opened only while input is wanted and closed after.
    evdev gives keys but no characters (no keymap), so typed text is not recorded; and Wayland
    gives apps no pointer position, so a click's position comes from the compositor where it
    tells (`hyprctl cursorpos` on Hyprland) and is otherwise unknown: the click is kept without
    coordinates, its frame shows the window in front, and it has no marker;
  - xcap takes screenshots through the desktop portal where available;
  - the open-apps list for exclusions adds the installed apps (`.desktop` entries) whose program
    is running, named by window class (`StartupWMClass`), because the window list only has
    X11 and XWayland windows;
  - Settings → This desktop shows the session, whether the window in front is seen, input access,
    click positions and a screenshot test; problem reports include the same.
