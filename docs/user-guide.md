# Handoff user guide

For the person whose work is being handed over. No technical knowledge needed.

## What Handoff does

You do a task the way you always do it. Handoff watches, takes screenshots when you click or
switch windows, and notes which app was in front. Afterwards it turns that into a guide: the
steps, with screenshots, and how long the task usually takes. You check the guide, fix any
wording, remove anything private, and export a folder to give to whoever takes over.

Nothing leaves your computer. There is no account and no upload.

## First time

1. Install Handoff and open it. On a Mac, the Settings tab shows three permissions to grant:
   Screen Recording, Accessibility and Input Monitoring. Press Grant for each, then quit and
   reopen Handoff (macOS only applies Screen Recording after a restart). Move the mouse and check
   Settings again: "Input hook verified" means everything works.
2. In Settings, under **Never record these**, add the apps that must stay private, for example
   Mail, Slack, WhatsApp, 1Password, or your banking site's window title. While one of them is in
   front, recording pauses by itself and the time is not counted.
3. Optional, for better guides: install [Ollama](https://ollama.com), then in a terminal run
   `ollama pull qwen3:4b`. Handoff finds it automatically. Without it the guide still works, but
   steps get plain names like "Work in Safari: Supplier portal" that you edit yourself.
4. Optional: on the Review screen, press **Download (30 MB)** under Guide once, so Handoff can
   read the text on your screenshots. That makes the step descriptions much more specific.

## Recording a task

1. On the **Record** tab, type the task name. Use the same name every time you do that task,
   for example "Monthly supplier invoices". The box suggests names you have used before.
2. Press **Record** and do the task as usual. You can close the window; the tray icon keeps
   recording. The chip shows "Recording", or "Paused: Mail is excluded" while a private app is in
   front.
3. If you take a break, press **Pause**, then **Resume**.
4. When the task is done press **Stop**, or press Cmd+Shift+R (Ctrl+Shift+R on Windows and
   Linux) from anywhere.
5. Choose **Review** to check the recording, **Keep** to count it as it is, or **Discard**.

The timer shows active time only: pauses and excluded apps are not counted.

## Reviewing

The **Review** screen shows what was captured.

- **Apps in this recording** lists every app with its number of screenshots. **Remove all** next
  to an app deletes every screenshot and click from that app. Use this when something private
  slipped in.
- **Breaks** lists stretches of five minutes or more with no activity. If that was a break, press
  **Yes, don't count it** so it is removed from the duration.
- **Screenshots**: click a thumbnail to see it large. **Delete** removes that one screenshot.
  **Hide an area** then drag over part of the picture to blur it, for example a customer's name.
- Press **Finish** when you are happy. Only finished recordings count toward "usually takes".

## Writing the guide

Under **Guide** on the Review screen, press **Write the guide**. Handoff reads the text on the
screenshots (if you downloaded text recognition), splits the recording into steps and writes a
title and a sentence for each. With a model this takes about a minute for a typical task; a
progress bar shows where it is.

Click any title or description to change it. Your edits are kept even if you press **Write it
again** later.

## Exporting

Press **Export guide…**, choose a folder, and Handoff writes a sub-folder named after the task
and the date. Inside:

- `guide.html`: open it in any browser. Screenshots are embedded, so it can be emailed on its own.
- `guide.md`: the same guide as Markdown, with the screenshots in `images/`.
- `playbook.json`: the same steps in a form an AI agent can follow.

Typed text is only included when **Record what I type** was on. Even then, card numbers, ID
numbers, email addresses, phone numbers and anything typed after a password prompt are replaced
with `[redacted]`.

## Getting "usually takes"

Record the same task name on several days. The **Library** tab then shows, for each task,
"usually takes 14 min (9 to 22), 5 runs". With one recording it shows "took 14 min (1 run)".
Export from the most recent recording and the guide carries that statistic.

## If something looks wrong

- **"In front: unknown on this desktop"** while recording: the computer is not telling Handoff
  which window is active. On a Mac this means Screen Recording is not granted yet; on Linux it
  happens on Wayland desktops.
- **No screenshots or zero clicks**: on a Mac, check the three permissions in Settings and
  restart Handoff after granting them.
- **Ollama not running**: open the Ollama app or run `ollama serve`. Guides still work without it.
- **Storage**: Settings shows how much space recordings use. Delete old recordings from the
  Library; exported guides are copies and are never affected.
