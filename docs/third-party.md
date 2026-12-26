# Third-party software shipped with Handoff

Handoff itself is under the Apache License 2.0 (`LICENSE`, with the credit to keep in `NOTICE`). Its Rust and JavaScript dependencies keep
their own licences, listed in `Cargo.lock` and `package-lock.json`.

## Fonts

Exports can use four bundled font families, all under the SIL Open Font Licence 1.1, with their
licences in `crates/export/fonts/`: Noto Sans and Noto Serif (the Noto Project Authors), Inter
(the Inter Project Authors) and Source Serif 4 (Adobe). They are embedded, subset, in the PDFs and
in full in the web pages that use them.

## ffmpeg and x264 (the video overview's encoder)

Every Handoff installer includes a separate program, `handoff-ffmpeg` (`handoff-ffmpeg.exe` on Windows), which
Handoff runs to turn the video overview's frames into an MP4. It is
[FFmpeg](https://ffmpeg.org) 9.0.2 built with [x264](https://www.videolan.org/developers/x264.html)
(commit `b35605ace3ddf7c1a5d67a2eb553f034aef41d55`), configured with everything off except what
the video needs, and no network support.

Built with x264, this ffmpeg is licensed under the **GNU General Public License, version 2 or
later**. It is a separate program that Handoff starts; Handoff's own code is not under the GPL.

- **Source:** the exact source archives it was built from, the licences and the build script are
  attached to the GitHub release
  [`ffmpeg-9.0.2`](https://github.com/LikeClockworkOrg/handoff-ffmpeg/releases/tag/ffmpeg-9.0.2), and
  `scripts/build-ffmpeg.sh` in this repository rebuilds the binaries from them. On request we
  will send the same source; write to james@likeclockwork.org.
- **Licences:** `LICENSE-ffmpeg-GPLv2.txt` and `LICENSE-x264.txt`, inside every installer (in the app's resources, `licenses/`) and on that release.
- **H.264:** encoding H.264 is covered by patents licensed through the Via LA AVC pool; small
  numbers of copies fall within its free allowance. To be looked at again before a wide release
  (docs/plan-video.md).
