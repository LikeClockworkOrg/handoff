# Plan: after M6

Status: agreed 31 October 2026 (see Decisions at the end). Built since: M7's password fields and
click targets for Windows and Linux (checked by type-checking for Windows here and building and
testing in a Linux container), all of M8 (follow along; testing a guide by following it), and
all of M9: the shared library, and short clips (of drags; animated GIF rather than WebP, which
the image library cannot write; hover menus are not filmed yet). Expands the "Later" part of [plan-next.md](plan-next.md).
M5 and M6 are built. Since: notarised macOS releases built on a Mac (`scripts/mac-release.sh`;
0.3.0 to 0.5.0 published), Apple's on-device model, the video overview ([plan-video.md](plan-video.md))
and branding ([plan-branding.md](plan-branding.md)). Still to do from here: updates (now planned to
install themselves, after asking once: [plan-updates.md](plan-updates.md), replacing item 10),
Windows and Linux by hand, clips of hover menus.

The rules stay the same: nothing leaves the computer unless the person asks for that one thing;
input is read only while recording (and, new here, while following a guide, when the person
turns that on); secrets are redacted in text and blurred in pictures; every feature gets an
end-to-end suite on the installed app.

## Order and why

| Milestone | Features | Size |
|---|---|---|
| M7 | Windows and Linux made real, privacy first | 1 to 1.5 weeks |
| M8 | Follow along, then test a guide by following it | about 1.5 weeks |
| M9 | Short clips, and a shared library without a cloud | about 1 week |
| Decide | Direct upload to Confluence, Notion, SharePoint; update checks | 3 days, half a day |

M7 comes first because of a privacy gap, not polish. On Windows and Linux, Handoff cannot yet
tell that a password field has the focus, so with typed-text capture on, keys typed into one
are kept. macOS has had this closed since the password-field work. The same platforms have no
click target names (guides say where, not what, was clicked) and do not recognise clicks on
Handoff's own window. Nobody should be told the app works there before this is fixed.

M8 is the feature that most changes a successor's first week, and the one competitors charge
most for. It is designed to work from an exported guide, so the person following does not need
the original recordings, which also makes M9's shared library useful.

## M7: Windows and Linux made real

### 1. Password fields (Windows: 1 day; Linux: 1 to 2 days)

- **Windows:** UI Automation (the `uiautomation` crate): the focused element's `IsPassword`
  property, asked on each key and by the window poller, exactly as `target::password_field_focused`
  does on macOS. Keys into the field are dropped, not counted, not typed, as on macOS.
- **Linux:** AT-SPI over D-Bus (the `atspi` crate): the focused accessible's role
  `PASSWORD_TEXT` or state `PROTECTED`. Works on GNOME and KDE when accessibility is on (it is by
  default on GNOME, and on KDE when an assistive tool asks; Handoff can ask). Without AT-SPI,
  Settings → This desktop says "Password fields cannot be recognised here: typed-text capture is
  turned off", and typed-text capture is disabled on that desktop.
- **Tests:** unit tests on the role and state mapping; the platform suites below type into a
  password field and check nothing is kept.

### 2. Click targets and Handoff's own window (Windows: 2 days; Linux: 2 days)

- **Windows:** UI Automation `ElementFromPoint`: the control's type, name and help text, mapped
  to the same `ClickTarget` (role, label) as macOS, through the existing `choose_label`. Clicks
  whose element belongs to Handoff's process are dropped, as `is_handoff_at` does on macOS.
- **Linux:** AT-SPI hit testing (`get_accessible_at_point` on the top-level window, then down).
  Slower and patchier than macOS, so it runs off the session thread with a 150 ms limit; a click
  without a target keeps its position, as today.
- **Tests:** label mapping unit tests per platform; the suites below click named buttons and
  check the guide names them.

### 3. Hand-run test kits (3 to 4 days; the Windows VM is skipped for now, see Decisions)

There is no Windows or Linux machine here, and CI only builds and runs unit tests. So:

- **Windows 11 on Arm in UTM** on this Mac (free, runs well on Apple silicon). A PowerShell
  test kit mirroring `scripts/mac-e2e.sh`: start Handoff on a fresh data folder, drive Edge and
  Notepad through UI Automation (`System.Windows.Automation`), record, write the guide, export,
  and check the same things: click targets named, password keys dropped, window crop, markers
  on the right pixel, network only to this computer (`Get-NetTCPConnection`).
- **Linux:** a shell kit for the user's Arch machine (Wayland: KDE or Hyprland) using `ydotool`
  for input and AT-SPI (`python3-atspi`) to find controls. Run by the user once with
  `scripts/linux-e2e.sh`; it writes a report to attach to a problem report.
- **What it needs from you:** a Windows 11 Arm ISO (free from Microsoft) for the VM, and one
  run of the Linux kit on your Arch machine.

### 4. Then: say it works there

Release notes, README and the user guide stop saying "not run by hand" for each platform once
its kit passes, and list what differs (Wayland does not give the pointer position on most
compositors, so click markers may be missing there).

## M8: follow along, then test by following

### 5. Follow along (4 to 5 days)

A successor opens a guide and Handoff walks them through it in a small window beside their
work.

- **Opens anything Handoff exported:** a guide or procedure folder (`playbook.json` and
  `images/`) or a handover pack, from Finder, the Library, or a shared folder (item 8). It does
  not need the original recordings, so it works on the successor's computer.
- **The window:** always on top, small (about 360 by 520), resizable; the current step's title,
  its why notes, the screenshot with the click marked, "Scroll down to …", and Back / Next.
  For a procedure, a "sometimes" step shows its condition and Skip; alternatives show "One of
  these" with a choice. Keyboard: arrow keys and Space; it never takes the focus from the app
  being worked in (a non-activating panel on macOS).
- **Moving on by itself (optional, off by default):** when turned on, Handoff watches the window
  in front (app and title, which it already reads) and clicks, only while following, and moves
  to the next step when the click matches the step's click target (its label) or the window
  matches the next step's. It never takes screenshots while following unless test mode is on
  (item 6). The Settings text and the window both say what is read.
- **Built from existing parts:** the playbook is the data; the window is a second Tauri window
  like the note window; matching uses `target_at` and the window poller.
- **Tests:** unit tests on step matching (target label, window title with numbers taken out, as
  procedure signatures do); a suite that exports a guide, opens it to follow, clicks through the
  steps in Safari, and checks the window moved on by itself and Back and Next work.

### 6. Test a guide by following it (2 to 3 days)

The guide's own test: someone who has never done the task follows it while Handoff records.

- **Follow and record:** in the follow window, "Record while I follow" starts an ordinary
  recording of the task, marked as a check of that guide (a `follow_of` on the run: the guide's
  `playbook.json` id and date).
- **Compare:** the run is aligned against the guide's steps with the procedure alignment
  (`align_run`), giving: steps the follower could not find (they spent long on the step, went
  back, or skipped it), steps they had to add, and steps done in another order.
- **Report back:** a short report (Markdown and PDF): "Step 4 took 6 minutes against 1 usually;
  the follower clicked around the Approvals page first", "The follower did a step the guide does
  not have: log in to the VPN". It goes to the guide's author as a file, and when the author opens
  it in Handoff, each finding becomes a question on their recording, answered as notes as today.
- **Agents:** an AI agent following `playbook.json` can be recorded the same way; nothing agent-
  specific is needed in Handoff.
- **Tests:** alignment unit tests with a follower who skips, adds and reorders; a suite that
  follows an exported guide in Safari with one step left out and checks the report says so.

## M9: clips and a shared library

### 7. Short clips (2 days)

For what a still cannot show: a drag (moving a file into a folder, resizing a column), a hover
menu, a slider.

- **When:** a drag (the mouse moving with the button down further than 40 points) or a hover
  menu (a window of a menu role appearing under the pointer) starts a short burst: a frame every
  200 ms for up to 4 s, same crop and blurring rules as other frames. Nothing else changes in
  capture; the burst stops at button up or when the menu closes.
- **In the guide:** an animated WebP in `guide.html` and `guide.md` (most viewers play it); the
  PDF and Word file show the last frame with a note "(a short animation in the web guide)".
  Blurring masks found by text recognition on any frame of the clip apply to all its frames.
- **Size:** a 4 s clip of a 1000 by 700 window is about 300 to 600 KB as lossy animated WebP;
  clips are kept only for steps in the guide.
- **Tests:** a suite drags a file between two Finder windows and checks the step has a clip with
  several distinct frames, and that the PDF shows its last frame.

### 8. A shared library without a cloud (2 days)

- **Point Handoff at a folder** (a network drive, a synced SharePoint, OneDrive or Dropbox
  folder) in Settings → Shared library. Handoff lists the exported guides, procedures and packs
  in it (anything with a `playbook.json`) in the Library under "Shared", read-only: open the
  guide, follow it (item 5), search it (titles, steps, notes and screen text from the
  playbook).
- **Publishing to it** is just exporting there: the export dialog offers the shared folder.
- **Nothing goes through a Handoff server**, because there is none; the sync tool the team
  already uses does the moving.
- **Tests:** unit tests on reading playbooks from a folder (skipping half-synced files); a suite
  exports to a folder, points the library at it from a second data folder, and searches and
  opens the guide.

## To decide

### 9. Direct upload to Confluence, Notion and SharePoint (about 3 days)

Today's Word and Notion files import cleanly by hand. Direct upload would save a few clicks per
guide and keep a link to update the page later.

- **How:** per destination, opt-in, with the person's own token (Confluence Cloud API token,
  Notion integration token, Microsoft Graph by device-code sign-in), kept in the system keychain.
  The destination's host is added to the network allowlist only while publishing; a preview
  lists every picture and every piece of text that will be sent before anything goes; the
  network watch in the tests checks only that host is contacted, only after Publish.
- **Against it:** it is the first feature that sends recordings off the computer by design. The
  shared folder (item 8) covers teams that already sync files.
- **Recommendation:** not now. Revisit if people ask for it after using the Word and Notion files.

### 10. Update checks (half a day)

Replaced by [plan-updates.md](plan-updates.md): updates that install themselves.


- **How:** opt-in and off by default, in Settings → Network: "Check for updates once a week"
  against GitHub Releases, listed on the network page and allowed in the allowlist only when on.
  It only tells; downloading is the person's choice. The Tauri updater (which needs its own
  signing key and installs updates itself) is not used.
- **Recommendation:** yes, after the notarised release, since without signed releases there is
  nothing trustworthy to point to.

## Decisions (31 October 2026)

1. **M7 first**, before follow along, because of the password-field gap.
2. **No Windows VM for now.** Windows code is checked by CI (build and unit tests on
   `windows-2022`) and by hand later; the PowerShell kit is written but not run until there is a
   Windows machine. CI has no Actions minutes until 1 November, and Windows and Linux cannot be
   built on this Mac, so M7 starts when CI can build it.
3. **Direct upload is left out** for now.
4. **Update checks:** opt-in, weekly, notify only, after the notarised release.
