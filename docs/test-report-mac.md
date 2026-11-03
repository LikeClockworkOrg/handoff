# macOS live test report

The first run of Handoff on a Mac, from a clean checkout to an automated end-to-end cohort.
Everything below was run on the machine described, by a script or by hand where noted; every
failure is listed with its cause and fix.

## Machine and toolchain

| | |
|---|---|
| Mac | Mac mini (Mac16,10), Apple M4, 16 GB |
| macOS | 27.0.1 (26A434) |
| Displays | LG 5K, 2560 x 1440 points at 2x (main); Samsung 1920 x 1080 at 1x, to the right |
| Rust | 1.99.1 (from `.mise.toml`, installed with mise) |
| Node | 22.23.4 |
| Ollama | 0.40.12, model `qwen3:4b` (2.5 GB) |
| Text recognition | ocrs 0.13 with the ONNX models (see failure 7) |
| Voice | Apple Speech (on-device) and whisper.cpp `ggml-base.bin` |
| Signing | Apple Development certificate (local builds only; see failure 1) |

## Results

| Phase | Result |
|---|---|
| 1. Toolchain and build | Pass. Builds and its 58 tests passed on macOS unchanged; DMG at `target/release/bundle/dmg/Handoff_0.1.0_aarch64.dmg`. |
| 2. Permissions | Pass. Screen Recording, Accessibility and Input Monitoring granted; Settings shows "Input hook verified". Two further one-off prompts exist on macOS 27 (failure 2, external drives). |
| 3. End-to-end cohort | Pass: 83 of 83 checks in the final unattended run (26 min). `scripts/mac-cohort.sh` runs it. |
| Unit tests | 113 Rust tests (was 58), `svelte-check` clean, Impeccable detector clean. |

### The cohort

`scripts/mac-cohort.sh` runs three suites against the installed, signed app with synthetic
input (cliclick and System Events), each on a fresh data folder (`HANDOFF_DATA_DIR`), and checks
the SQLite store and the exports.

| Suite | Checks | What it covers |
|---|---|---|
| `mac-e2e.sh` | 37/37 | The brief's Phase 3: an exclusion added in Settings; the task recorded twice through the UI across TextEdit, Finder and Safari (Safari on the 1x display) with typing, Cmd+S, 25 s idle and a visit to a window titled "payslip"; DB checks (two runs, app names and titles on every frame, clicks with coordinates, Cmd+S, nothing from the excluded window, an `exclusion:` pause, `paused_ms > 0`, nothing captured from Handoff itself); a note typed during run 2; OCR install, guide written by the model, export, `playbook.json` against the schema; click markers; `guide.html`; "usually takes 54 s (41 s to 1 min), 2 runs" in the Library. |
| `mac-e2e-noisy.sh` | 16/16, 4 runs in a row | The same task done with five Safari tabs (news, inbox, expense policy, weather), Calculator, System Settings and bursts of app switching. The three core actions must be steps, in order; clear noise must be left out as detours; at most 8 steps in the guide; the summary must not mention the noise. |
| `mac-e2e-scenarios.sh` | 30/30 | A: new folder and a saved report; B: Cmd+A/C/V/Z/S labelled; C: one task four times ("usually takes ... 4 runs"); D: an app excluded from the Settings suggestions; E: typed text kept locally and redacted in every export; F: Remove all, Leave out a title, Delete recording. |

Click markers: every marker checked lies on the control that was clicked, on both displays
(screen (1031, 424) maps to image (1031, 424) on the 2x display; (2776, 308) on the 1x display
maps to (216, 308) in that display's frame). The mapping needed no change: xcap reports
monitors and rdev/CoreGraphics report clicks in the same global points, and frames are stored
at logical resolution.

### Timings (M4, qwen3:4b)

| | |
|---|---|
| Release build (`npm run tauri build`) | about 3 min (first build 2 min 30 s of Rust) |
| One recorded run in the standard test | 70 to 90 s of activity |
| Writing a 5-step guide | 35 to 53 s (text recognition, click targets, descriptions, detour check, summary) |
| Writing a 14-step guide (noisy session) | 95 to 113 s |
| Text recognition, one 1080p frame | 0.3 s |
| Whisper base, 5.8 s of speech | 0.7 s |
| Capture cost per kept frame, 5K display | about 100 ms (65 ms downscale, 17 ms hash, 20 ms WebP); 1.5 to 1.7 MB per frame |
| Idle (not recording) | 0% CPU, about 115 MB memory |
| Standard e2e suite | 6 to 7 min; noisy 6 min; scenarios about 15 min |

## Failures found, and fixes

In the order they were hit.

1. **Permissions lost on every rebuild.** An ad-hoc signature is a hash of that build; macOS
   ties grants to it, so each rebuild was a new app. Fix: `scripts/mac-build.sh` signs with the
   first Developer ID or Apple Development identity in the keychain (ad-hoc only as a fallback,
   with a warning). Grants now survive rebuilds; verified by rebuilding with no new prompt.
2. **Black frames and "UserNotificationCenter" as the app.** On macOS 15 and later the first
   capture through the window-list API raises a separate prompt ("bypass the system private
   window picker"); while it is up, frames are black and the prompt is the front app. Fix:
   Settings takes one throwaway capture so the prompt comes during setup; documented.
3. **Handoff recorded itself and system prompts.** Fix: Handoff and the system's permission,
   password and lock-screen prompts are never captured (no frames, events or pause; the clock
   keeps running).
4. **The model invented details** ("Open the March invoice in the supplier portal" on a run
   with no March invoice and no portal). Cause: the prompt's own example, which the 4B model
   copied. Fix: the example became a pattern with placeholders, the model is told to write
   instructions using only names from the material, and `grounded()` rejects a reply naming a
   capitalised word or number that the material lacks (tolerating OCR-damaged words such as
   "Octobe"; numbers must match exactly).
5. **No keystrokes from automation.** The rdev fork taps at the HID level; keystrokes posted by
   System Events, cliclick, accessibility and remote-control tools enter at the session level and
   never arrived, while posted mouse events did. Fix: Handoff's own listen-only CGEventTap at
   the session level on macOS (rdev kept elsewhere); modifiers read from each event; tap
   re-enabled after timeouts and retried until Input Monitoring is granted. Documented in
   `docs/architecture.md`.
6. **Typing froze the app.** WebKit's autocorrect panel held the main thread in a nested loop
   (seen in a `sample` of the process), so keystrokes and Apple Events stalled. Fix: autocorrect,
   auto-capitalise and spellcheck off on the task-name and exclusion fields.
7. **Text recognition could not install.** The ocrs project's `.rten` model URLs now answer
   403. Fix: download the published `.onnx` models (rten loads them natively); `.rten` copies
   already downloaded still work. Open: host our own copy for releases.
8. **Untitled frames between windows.** The moment after a document closes, the front app has
   no window; Handoff captured it as a frame with no app or title. Fix: keep the last window when
   tracking was working and a window is momentarily missing.
9. **Storage drive renamed.** Moving the data to an external drive worked, then the drive was
   renamed ("External" to "Globx") and every path broke. Fix: the storage pointer records the
   volume UUID and the path within it, and follows the drive to its new mount point. A second
   bug in the fix (diskutil rejects a folder inside a volume) was caught and fixed by asking
   `statfs` for the mount point first.
10. **The model could not tell which button was clicked** ("Download remittance" written up as
    a third "Approve invoice"). Fix: each click records the control under the pointer from the
    accessibility API (`button "Download remittance"`); without one, the text under the click is
    read from a small OCR crop. Both reach the model and the playbook.
11. **Detours became steps, and the summary rationalised them** ("involves checking relevant
    headlines and weather forecasts as part of the workflow"). Asked per step, the 4B model said
    every step belonged. Fix: the whole run is judged at once, by two questions to the model (at
    temperature 0) and the run's shape (a brief one-off window unrelated to the task name). Two
    agreeing make a detour; when that would leave out more than two thirds of the run, all three
    must agree. A step with a note is never a detour. Detours are folded on the Guide step and
    left out of the export and summary unless included. The first version threw the whole vote
    away when it passed half the run, which on one noisy run left every detour in; the cohort's
    repeated noisy runs caught that.
12. **Shortcuts credited to the wrong app.** Short steps without clicks merged into the
    previous step whatever its app, so Safari tab switches appeared under Calculator. Fix: merge
    into the same app; a pure glance at another app contributes only its time.

13. **Typed secrets leaked in fragments (privacy).** With "Record what I type" on, a burst of
    typing was cut one second after it *started*, mid-word: "jane.doe@example.c" and "om card
    4111 1111". Redaction recognises whole emails and card numbers, so the fragments reached the
    export. Found by cohort scenario E. Fix: a burst ends only after a second *without* keys
    (capped at 30 s or 500 characters); the export also joins a step's bursts typed less than
    3 s apart before redacting; and the raw `events[]` in `playbook.json` no longer carry typed
    text at all (the step's joined, redacted `typed` does).

14. **The model repeated typed secrets (privacy).** With typing kept, the model was given the
    typed text unredacted and wrote it into the step ("Type 'Contact jane.doe@example.com card
    4111 1111 ...'"); the `typed` fields were redacted but model-written text was not. Found by
    cohort scenario E after fix 13. Fix: the model only sees redacted typed text and redacted
    screen text, and every model-written field (step titles and descriptions, summary,
    prerequisites) is redacted again on export. The recorder's own notes are left as written.

Problems in the test harness itself, fixed along the way: cliclick's `kd:cmd` did not
reliably hold Cmd for the next key (System Events `keystroke ... using command down` instead);
System Events types digits on the keypad, which Safari ignores as tab shortcuts (key codes
instead); Safari opens several files as windows (Window > Merge All Windows); the task field's
suggestion list is a separate small window in front of the main one; the folder dialog
remembers its last path; and typing into Handoff before its field had focus pressed whatever
button had focus; confirming an armed button by its new label took longer than the button
stays armed (the confirm pattern now also stays armed 6 s and no longer disarms on blur); and
(a shared helper had also kept the export dialog's first two steps, which left
a modal dialog open after a scenario that only writes a guide).

Environment issues on this Mac: the internal disk was 97% full (452 MB free); build output,
Xcode DerivedData and Archives were moved to the external drive behind symlinks (simulators
cannot run from that drive, which is mounted `noowners`, so they stayed). Handoff's own data
was moved there through its new Storage setting.

## Design review

The UI was reviewed with Impeccable (`critique`, 17/40 before), Emil Kowalski's design
engineering rules and Taste's app-screen rules, then reworked: a native macOS look (system
accent, grouped lists, Mac-sized controls, segmented tabs); Review as Check, Guide, Export with
one primary action at a time; every app and window title that reaches the guide listed for
removal; one confirm pattern for every destructive action; accessible labels, keyboard
navigation and reduced motion. Impeccable's detector reports no findings on the result.

## After the first test

Work since, each change tested on the installed, signed app on this Mac:

| Suite | Checks | Result |
|---|---|---|
| `mac-e2e.sh` (with frames cropped to the window, the network watch, input only while recording) | 38 | 38 passed |
| `mac-e2e-menubar.sh` (menu bar recording, ⌃⌥N note, pause, Stop and review, menu clicks not recorded) | 21 | 21 passed, three runs in a row |
| `mac-e2e-procedure.sh` (three variants of a task, procedure, question answered, rebuild, export with `guide.pdf`, corrections: merge, untouched steps keep their wording, undo, leave a run out, include it again; handover pack) | 37 | 37 passed (the pack's overview check corrected after the run and confirmed on its output) |
| `mac-e2e-blur.sh` (a page with an email address and card number: found, pixelated in the export and its PDF, kept out of the text, Show in Review) | 19 | 19 passed |
| M5: `mac-e2e.sh` with the Word and Notion checks | 41 | 41 passed |
| M5: `mac-e2e-scroll.sh` (a scroll past a screenful kept as one movement, "Scroll down to “Confirm payment”", the playbook's scrolls; editing: move, box, crop, split, merge, the exported picture) | 26 | 26 passed |
| M5: `mac-e2e-blur.sh` with the Word and Notion checks | 23 | 23 passed |
| M6: `mac-e2e-procedure.sh` with versions (kept per change, What changed since the email run was left out) and search (steps, screen text, a result opens the recording) | 45 | 44 passed; the last check looked for a tab as text and was corrected, then confirmed by hand |
| Rust unit tests | 135 | all passed |

Problems these found and fixed:

1. **Exports carried the desktop.** Frames were whole displays, so screenshots and the OCR text
   in `playbook.json` included desktop file names. Frames are now cropped to the window in front.
2. **Handoff's own window was in its frames** (the model described its timer). It is now left
   out of screen captures while recording, and frames are cropped anyway.
3. **A click that brought an excluded window forward was recorded** before the window poller
   noticed. Clicks now re-check the window in front first.
4. **Stop hung the app** once the menu bar updated from the capture thread (each thread waited
   for the other). Menu updates now run from a task.
5. **Shortcuts stopped after the menu bar menu was used**: macOS withholds an app's hot keys until
   it is activated again. Handoff activated and handed back once the menu closed (since replaced:
   activating closed the menu on other Macs; see "3 November" below).
6. **Clicks on Handoff's own menu were recorded** as part of the task. They are found through the
   accessibility API and dropped.
7. **A note about one step also landed on the steps before and after it**: notes over a span
   matched steps that only touched its ends. Fixed in `Note::covers`.
8. **The input hook ran from launch to quit.** Input is now read only while recording (and for
   20 s on the Settings check).
9. **The test kit**: a race when adding the exclusion, the menu read while it rebuilt, keys sent
   as characters that Option turns into dead keys; all fixed in the scripts.

Text recognition on macOS now uses Apple Vision: the README demo's portal screen, which ocrs read
as "Monthlv supplier invoices" and "Safarl Sunplier Porta", reads correctly row by row in 0.2 s.

## 3 November: the video overview and branding

The cohort (`scripts/mac-cohort.sh`) now has fourteen suites, adding `mac-e2e-video.sh` (24
checks: format, length, each step's caption read off its frame, the caption editor, lengths) and
`mac-e2e-brand.sh` (38 checks: a brand made in Settings reaching the web page, PDF fonts and logo,
Word styles, Markdown, the video and the Follow window, then Handoff's look again).

What the new suites and a full cohort found:

1. **The model made short captions worse**: "Open invoices in Acme supplier portal" became
   "Scroll down to Open invoices. Click button 'Open invoices'". Titles of up to seven words are
   now the captions as they are.
2. **The caption editor's fields** shrank inside the shared library's list and hid behind the
   Review screen's action bar. Fixed; Edit captions opens on the first caption.
3. **A 30-step guide's video came to 90.4 s**, over the limit (frame rounding). Fixed.
4. **Apple's on-device model wrote no captions**: it closes its JSON list with `}`. Its replies
   are now mended (`apple::mend_brackets`).
5. **The Notion zip lacked the brand's logo** its Markdown shows. Fixed.
6. **The menu bar suite's note was lost**, which turned out to be the test kit: `hidkey` set
   Control and Option only as flags on the key, so the system kept them held and everything typed
   next arrived as Control-Option presses. It now presses and releases the modifier keys. On the
   way: after the menu bar menu has been used, macOS withholds Control-Option-N until Handoff is
   next activated, and activating it closes the menu (the 0.3.0 bug) or is refused in the
   background; the note window then asks for a click, which now reaches the box
   (`accept_first_mouse`) and gives its page the keyboard.

## Still open

- **Apple's speech recogniser** is built and wired but not yet exercised live: the Mac's
  microphone is a Bluetooth headset, so the tests could not play speech into it. It needs one
  spoken note by a person (and the Microphone and Speech Recognition prompts). Whisper is tested
  end to end on synthesised speech.
- **Detour detection is a judgement.** Over four consecutive noisy sessions it left out 6 to 8
  steps and every piece of clear noise each time; it varies on the ambiguous ones (the inbox,
  the expense policy, Calculator, Finder), which a reviewer could keep or drop too. The Guide
  step shows what was left out so a person can correct it.
- **Notarisation** is done on the Mac with `scripts/mac-release.sh` (Developer ID certificate and
  a stored notarytool profile); the release workflow can do it too once the six repository
  secrets are set (`docs/releasing.md`).
- **Windows and Linux** were not run by hand. CI builds and tests both; Linux on Wayland now reads
  input from `/dev/input` and Settings → This desktop shows what works, which needs a run on a
  Wayland desktop.
- Next (`docs/plan-later.md`): update checks, Windows and Linux by hand, clips of hover menus.
