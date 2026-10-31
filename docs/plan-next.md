# Plan: what comes after M4

Status: M5 and M6 built on 30 October 2026, except the notarised release (waiting on the Apple
secrets and on GitHub Actions minutes). First proposed the same day. M4 (procedures, corrections, questions), password fields,
automatic blurring, PDF export and the handover pack are built and tested on macOS.

Where Handoff stands against Scribe, Tango and Guidde: it is alone in keeping everything on the
computer and in building one procedure from many recordings. It is behind on four things people
notice in the first minute: scrolling is not in the guide, guides cannot be edited beyond their
text, there is no way to put a guide where the team reads, and the Mac app is not notarised.
Those come first. The procedure work comes next, then the larger bets.

Every feature keeps the rules Handoff has today: nothing leaves the computer unless the person
asks for that one thing; input is read only while recording; secrets are redacted in text and
blurred in pictures; each feature gets an end-to-end suite on the installed app.

## M5: close the gaps people see first

### 1. Scrolling (about 1 day)

Today a scroll is not recorded, so a guide jumps from the top of a page to a button further down.

- **Capture.** Scroll events from the same input hooks as clicks (macOS event tap: add the scroll
  wheel to the mask; Windows and X11 through rdev's `Wheel`; Wayland through evdev `REL_WHEEL`),
  only while recording. Bursts are joined like typed keys: one `scroll` event per pause, with
  direction, total distance and the window.
- **Frames.** A frame at the end of each scroll burst (the heartbeat already catches most), so
  the step has a picture of where the scroll ended.
- **Guide.** A step whose click follows a scroll says so: "Scroll down to *Payment details*",
  naming the target from the clicked control's accessibility label or the OCR text nearest the
  click. `playbook.json` gains `scroll` events so an agent scrolls before looking.
- **Tests.** A long Safari page with the button below the fold: the step mentions scrolling and
  names the section; the marker lands on the scrolled frame.

### 2. Edit the guide (2 to 3 days)

Today steps can be renamed, left out and deleted; screenshots can be hidden or blurred.

- **Steps:** reorder (drag or move up and down), merge two neighbours, split one at a screenshot.
  Stored as edits on `step` (`user_edited` already exists), so writing the guide again keeps them
  unless the person asks to start over.
- **Screenshots:** pick which screenshot a step shows (any frame inside the step), crop it, and
  add a box or an arrow. Edits are kept as data (crop rectangle, shapes) and drawn at export,
  like click markers and blurring, so the recording is never changed.
- **Tests.** Reorder, merge, split, choose a frame, crop and draw; export and check order, image
  size and that the drawn box is in the image.

### 3. Put guides where the team reads (2 days for files, 3 more for direct upload)

The person chooses; nothing is sent by default.

- **Phase A, no network:** exports the tools import cleanly. A Notion import zip (Markdown with
  images alongside), a Confluence-ready page (Word `.docx`, which Confluence and SharePoint import
  with images), and a Google Docs-ready `.docx`. One renderer from the guide's Markdown, as the
  PDF is today.
- **Phase B, direct upload, opt-in per destination:** Confluence Cloud, Notion and SharePoint
  through their APIs. The token is kept in the system keychain; the destination host is added to
  the network allowlist only while publishing; a preview lists every picture and text that will
  be sent before anything goes. Network tests extend the existing watch: only the chosen host,
  only after the person presses Publish.
- **Decision for you:** whether phase B is wanted at all, given the local-only promise. Phase A
  covers most handovers.

### 4. Release properly (half a day, waiting on the Apple secrets)

- Notarised v0.3.0 from the release workflow; `spctl` and a fresh-Mac install check.
- Optional, opt-in, off by default: "Check for updates" against GitHub Releases, listed in the
  network page and the allowlist like the model download.

## M6: procedures that keep up with the task

### 5. Better questions (1 day)

The rest of phase 2 in `plan-procedures.md`: ask about long waits ("You waited 3 minutes on the
Approvals page. What were you checking?") and about steps whose purpose the model cannot tell
(it is asked for a confidence when writing; the least certain few get "Why is this done?").

### 6. Check a new recording against the procedure (2 days)

After a recording of a task that has a procedure: "You skipped step 3 (second approval). On
purpose?" and "This is new: you exported a CSV. Is it part of the task now?". Answers become
notes or corrections. Built on the existing alignment: the new run is aligned against the
procedure's columns and the gaps become questions.

### 7. Procedure versions (2 days)

Keep each built procedure instead of only the last one; show what changed since a date ("since
July: the remittance comes by email, a step was added"). Runs recorded months apart weigh by
recency when they disagree.

### 8. Search (1 day)

Search across tasks, steps, notes and screen text: "where do I use the Supplier Portal?". Local
SQLite full-text index, built as guides are written.

## Later: larger bets

Planned in detail, with an order, in [plan-later.md](plan-later.md).

### 9. Follow along (3 to 5 days)

The person taking over opens a guide in a small always-on-top window: the current step, its
screenshot and why, with Next and Back. Optionally Handoff watches (only while following) and
moves to the next step when the screen matches the step's window and text, as Tango's guidance
does in the browser, but for any app and without injecting anything into it. The same run can be
recorded, which gives:

### 10. Test a guide by following it

A person (or an agent using `playbook.json`) follows the guide while Handoff records; the run is
compared with the procedure and the differences become questions for the author. The guide's own
test.

### 11. Short clips (2 days)

For what a still cannot show (a drag, a hover menu): a few seconds of frames around the step as
an animated image in the guide and the PDF's first frame.

### 12. Windows and Linux made real (3 to 5 days)

Windows click targets through UI Automation (as macOS has through accessibility), a hand-run of
the cohort on Windows 11 and on Arch with Wayland, and the fixes they find. Needed before telling
anyone the app works there.

### 13. A shared library without a cloud (2 days)

Point Handoff at a shared folder (a network drive, a synced SharePoint or Dropbox folder) to read
other people's packs and procedures alongside your own, read-only. Teams get a common library
and nothing goes through a Handoff server, because there is none.

## Suggested order

| Milestone | Features | Size |
|---|---|---|
| M5 | Scrolling, edit the guide, import-ready exports (3A), notarised release | about 1.5 weeks |
| M6 | Better questions, check a new recording, versions, search | about 1.5 weeks |
| Later | Follow along, test by following, clips, Windows/Linux, shared library, direct upload (3B) | as wanted |

## Decisions for you

1. Direct upload to Confluence, Notion or SharePoint (3B): wanted, or are import-ready files
   enough?
2. Update checks: wanted, if opt-in and off by default?
3. Follow along (9): worth moving up? It is the feature that most changes what a successor's
   first week looks like, and the one competitors charge most for.
