# Plan: a video overview of a guide (M10)

Status: agreed 2 November 2026; built the same day on macOS: the ffmpeg builds and release
(M10a), the timeline, frames, encoder, Export switch and shared-library button (M10b), and the
captions with the editor (M10c). Left of M10d: running the video on Windows and Linux by hand
and the GIF fallback.

Lengths (3 November, asked for after the first runs): **Short** (steps always done, 1.8 to 3 s
each, at most 45 s), **Standard** (as planned, at most 90 s) and **Full** (every step, no limit),
chosen on the export switch or in the video panel, which shows the estimated length and steps
before anything is made; remembered in Settings and saved in `overview.json`.

`scripts/mac-e2e-video.sh` (21 checks, 3 November) records a task in Safari, exports it with the
video on and reads the video back: format, length against the timeline, each step's number and
caption read off its frame, guide.html, the caption editor and Make again. Its first runs changed
the design: the model's rewrites of already short step titles were worse than the titles ("Open
invoices in Acme supplier portal" became "Scroll down to Open invoices. Click button 'Open
invoices'"), so titles of up to seven words are now the captions as they are and only longer ones
go to the model; and the caption editor's fields were squeezed inside the shared library's list
and hidden behind the Review screen's action bar, so it now starts with the first caption centred
and selected.

A short MP4, about a minute, that flies through an exported guide: each step's screenshot, the
camera easing in to where the click was, a short caption over it, and the next step. Someone
taking a task over watches it once to see the shape of the task, then follows the guide. It is
not a screen recording: it is made from the exported, already blurred screenshots.

The rules stay the same: nothing leaves the computer; the video is made only from what the
person has already reviewed and exported; every feature gets an end-to-end suite.

## What the person sees

- **Export** (3 Export on the Review screen, and a procedure's export) gets a **Video overview**
  switch, off by default and remembered. With it on, the export also writes `overview.mp4` and
  `guide.html` shows the video at the top.
- Any exported guide in the Library, a shared library's included, gets **Make a video
  overview**, so older guides can have one without exporting again.
- After it is made, **Captions** lists the caption for each step, editable; **Make again**
  renders the video again from the edited captions, without the model.
- Progress shows in the export panel ("Writing captions…", "Making the video: step 4 of 12").
  It takes about 10–40 seconds; the guide itself is ready before the video starts.

## How it is made

Four stages. Only the second uses a model, for one short piece of text; the rest is ordinary
code, so the video is the same every time for the same guide and captions.

```
exported guide folder ──▶ 1 Plan ──▶ 2 Captions ──▶ 3 Frames ──▶ 4 Encode ──▶ overview.mp4
(playbook.json or        (timeline)  (model, or    (Rust image  (a bundled
 pack.json, images/,                  step titles) drawing)      ffmpeg, H.264)
 clip GIFs)
```

The input is the exported folder, read with `export::follow::read_guide`, the same reader
Follow along uses. That makes it work for a single recording, a procedure from several
recordings and a guide from the shared library alike, and keeps the recording database out of
it.

### 1. Plan: the timeline (code)

| Part | Rule |
|---|---|
| Opening card | 2.5 s: the task name, "9 steps · usually about 12 minutes" |
| A step | 1.6 s + 0.33 s per caption word, between 2.2 and 4.5 s |
| Camera | Whole screenshot for the first third, then eases (ease-in-out) to the click, so the clicked area fills about half the frame, at most 2.2×; holds there |
| No click (a shortcut, typing) | A slow 1.1× push towards the middle instead |
| A drag clip | Its frames play in the step's slot at 5 frames a second, no camera move |
| Between steps | A 300 ms cross-fade |
| Sometimes-done step | Tagged "Only sometimes", with the condition when known |
| One-of-these step | The first choice, with "or: …" naming the others |
| Closing card | 2 s: "The full guide is in guide.html" |
| Length | At most 90 s: over that, sometimes-done steps are left out first (the card says how many), then every step is shortened towards 2.2 s |

The click positions are already in a recording's `playbook.json` (each click's `image` point,
crops allowed for). A procedure's `playbook.json` does not have them yet: M10a adds a `clicks`
list to its steps, from the recording whose screenshot the step shows, and to
`docs/playbook-schema.json`. Without a click the camera does the slow push instead.

### 2. Captions (the local model, one call)

- **In:** the steps' titles and details from the guide, as text. They have been reviewed and
  redacted already. No screenshots go to the model.
- **Out:** JSON, `{"captions": [{"step": 1, "text": "Open the supplier portal"}, …]}`: up to
  seven words each, imperative, no names, numbers or file names. One call for the whole guide,
  or one per 40 steps, at temperature 0.2. This is a small job: Apple's on-device model or a
  3–4B Ollama model does it in a few seconds.
- **Checked in code:** one caption per step, seven words or fewer, nothing that is not in that
  step's title or detail. A caption that fails, or every caption when there is no model, is the
  step's title shortened at a word boundary. A model therefore makes the video better, but is
  never needed for it.
- Saved as `overview.json` in the guide folder (captions and the timeline settings), which the
  Captions editor changes and **Make again** reads.

### 3. Frames (code)

- 1280×720 at 30 frames a second. Screenshots are the size of the window they show, so each is
  fitted inside the frame on the window-grey ground, never stretched.
- The caption is a band along the bottom: the step number, then the caption, in Noto Sans (the
  font the PDF already embeds), drawn with `imageproc`'s text drawing. A thin progress line
  runs along the top. The red click mark is already drawn on the exported screenshot.
- Moves are drawn with bilinear sampling. While the camera holds still, one frame is sent with
  a duration rather than drawn again and again. A minute of video is about 1,800 frames, of
  which a few hundred are actually drawn: a few seconds' work, in parallel across steps.

### 4. Encode (a bundled ffmpeg, for now)

Decided 2 November 2026: bundle ffmpeg on every platform for now, and swap in a platform's own
encoder later if size, licensing or quality call for it.

- **Behind one small interface** (`begin`, `push(frame)`, `finish`) in the export crate, so
  AVFoundation on macOS or Media Foundation on Windows can replace ffmpeg later without touching
  the timeline, the frames or the UI.
- **One code path everywhere:** the same video on macOS, Windows and Linux, and the Windows
  path is the same code that is tested here on the Mac and in the Linux container (there is no
  Windows machine to test platform code on).
- **A trimmed build, made by us:** `scripts/build-ffmpeg.sh` builds ffmpeg with x264 and
  nothing else needed: raw frames in on a pipe, H.264 in an MP4 out (`--disable-everything`,
  then only the rawvideo demuxer, the pipe and file protocols, the libx264 encoder, the mp4
  muxer, `--disable-network`, static). About 5–10 MB a platform instead of the 70–100 MB of a
  full build. Built once per version on this Mac: macOS Apple silicon and Intel natively,
  Windows with MinGW (as `scripts/windows-check.sh` does), Linux in the Docker image. The four
  binaries and their source archives go on a GitHub release (`ffmpeg-<version>`) with
  SHA-256 sums; the release workflow downloads them and checks the sums, so CI never spends
  minutes compiling ffmpeg.
- **Shipped as a separate program** (Tauri's `externalBin` sidecar), signed and notarised with
  the app on macOS. Handoff starts it with fixed arguments and feeds it frames on standard
  input: `-f rawvideo -pix_fmt rgba -s 1280x720 -r 30 -i - -c:v libx264 -preset veryfast
  -crf 23 -pix_fmt yuv420p -movflags +faststart overview.mp4`. Built without any network
  protocol, it cannot reach the network (`docs/network.md` says so).
- **Licence:** ffmpeg built with x264 is GPL. As a separate program it sits beside Handoff
  (Apache 2.0) rather than inside it; each release carries the exact source of the ffmpeg and x264 it
  ships and their licences, listed in `docs/third-party.md` and in the app's About box. Encoding
  H.264 is covered by the AVC patent pool's free allowance (the first 100,000 copies a year); to
  be looked at again before a wide release, and one reason the interface keeps a platform
  encoder within reach.
- **If ffmpeg cannot run** (removed, blocked by security software): say so, and make
  `overview.gif` at 640 px and 5 frames a second with the code that makes the drag clips.

## Privacy

- Made only from the exported folder: blurred areas, hidden areas, left-out window titles and
  deleted screenshots stay that way, because the video never touches the recording.
- The model sees only the reviewed step text, on the computer; it never sees a picture.
- The captions in `overview.json` are what the video shows, and can be read and edited before
  the video is passed on.

## Tests

- **Unit:** timeline lengths and the 90-second rule; the camera never shows outside the
  screenshot and the click stays in view; caption checks and the fallback; frames compared with
  small reference images; encoder output read back (macOS: `AVAsset` duration, size and codec).
- **Linux in Docker:** the bundled ffmpeg, and without it (the GIF fallback).
- **The ffmpeg builds:** each binary runs, reports only the encoder, demuxer, muxer and
  protocols it was built with, and has no network protocol.
- **End to end** (`scripts/mac-e2e-video.sh`): record a short task, export with Video overview
  on, then check with `ffprobe` that the file is H.264 at 1280×720, that its length matches the
  timeline to half a second, that a frame from each step's slot matches its screenshot, and that
  `guide.html` embeds the video. Then edit a caption, **Make again**, and check the frame text
  changed (by OCR on the frame, as the suites already do on screenshots).

## Milestones

| Part | What | Size |
|---|---|---|
| M10a | `build-ffmpeg.sh` and the four binaries; sidecar in the bundle and release workflow; third-party notices | 1 day |
| M10b | Timeline, frames, encoder interface on ffmpeg, Export switch, Library button, `guide.html` embed; procedure clicks | 3 days |
| M10c | Captions from the model, `overview.json`, the Captions editor, Make again | 1 day |
| M10d | Windows (cross-built, type-checked) and Linux (Docker, run end to end); the GIF fallback | half a day |
| Later | A spoken voice-over from the system's speech voices (on-device), and 1080p | 1 day |

## Decisions proposed

1. **Off by default**, a switch on Export that is remembered. It adds 10–40 seconds to an export
   and not every handover needs it.
2. **720p, about a minute at most.** Small enough to email (roughly 5–10 MB) and long enough for
   12–20 steps; the full guide is there for the rest.
3. **No voice in the first version.** The captions carry it; a voice-over can come later from
   the same captions.
4. **Bundle ffmpeg for now** (decided): a trimmed build with x264 on every platform, behind an
   encoder interface so a platform's own encoder can replace it later.
