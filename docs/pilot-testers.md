# Trying Handoff: a note for pilot testers

Thank you for trying Handoff. It records how you do a task on your Mac and turns that into a
step-by-step guide, with screenshots, for whoever takes the task over. This note covers what you
need for the pilot; the full [user guide](user-guide.md) has the rest.

## Before you start

- **A Mac** with macOS 12 or later. Apple silicon (M1 or later) is tested most.
- **Permission to record.** Handoff takes screenshots of the window you are working in. If you
  try it on work systems, check that your employer is happy with that, and during the pilot
  please do not record customers' details, health or payment data.
- **Ten minutes** for the first recording.

## Installing

1. Open `Handoff_0.4.0_aarch64.dmg` (or `Handoff_0.4.0_x64.dmg` on an Intel Mac) and drag Handoff to Applications.
2. Open Handoff from Applications. It is signed and checked by Apple, so it opens like any other
   app.
3. On the **Settings** tab, press **Grant** for Screen Recording, Accessibility and Input
   Monitoring. macOS opens System Settings for each; turn Handoff on there.
4. Quit Handoff (Cmd-Q) and open it again: macOS only applies Screen Recording after a restart.
   Move the mouse, then check Settings shows **Input hook verified**.

## Keeping things private

- In Settings → **Never record these**, add the apps that must stay private (Mail, Messages,
  WhatsApp, your password manager, your bank). Recording pauses while one of them is in front.
- Password fields are never recorded, and Handoff blurs email addresses, card numbers, phone
  numbers and codes it finds on screenshots.
- Everything stays on your Mac. There is no account and no upload. The guide is only shared
  when you export it and send it to someone yourself.

## A model to write the guide

Settings → **Local model** suggests one for your Mac's memory:

- With macOS 26 and Apple Intelligence on, **Apple's on-device model** needs nothing installed.
- Otherwise install [Ollama](https://ollama.com), open it, and press **Download** next to the
  suggested model in Settings (a few GB, once).

Without a model, Handoff still makes the guide, with plain step names you edit yourself.

## What to try

1. **Record a real task** you do regularly: on the Record tab, type its name, press **Record**,
   do the task as usual, press **Stop**, then **Review**.
2. **Check** what was captured, **write the guide**, fix any wording, and **export** it.
3. **Give the exported guide to someone** and ask them to do the task from it, ideally with
   **Follow this guide**, which shows one step at a time beside their work.
4. If you can, record the same task a second time on another day: Handoff then learns which
   steps are always done and which only sometimes.
5. When exporting, turn on **Also make a video overview**: a short video of the steps for the
   person taking over. Tell us whether it helped them, and whether the captions made sense.

## Telling us what happened

- **Something broke or looked wrong:** Settings → **Problems** → **Report a problem…**. You see
  exactly what will be sent before your email app opens; nothing is sent until you press Send.
- **Anything else** (a step that made no sense, a guide your colleague could not follow, what
  you expected and did not get): email james@likeclockwork.org. Screenshots help, but please
  blur anything private first.

There are no automatic updates yet; we will email you when a new version is ready.
