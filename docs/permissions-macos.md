# macOS permissions

Handoff needs three grants in System Settings, Privacy & Security. All three are requested on
first use; this page explains what each one is for and what breaks without it.

| Permission | Used for | Without it |
|---|---|---|
| Screen Recording | Screenshots (xcap) and window titles (active-win-pos-rs) | Screenshots fail; window titles come back empty, so title exclusions cannot match. |
| Accessibility | Global mouse and keyboard listener (rdev) | The listener starts but never receives an event. No error is raised. |
| Input Monitoring | Same listener on macOS 10.15 and later | As above. |

## Verifying

The Settings tab shows a checklist backed by `tauri-plugin-macos-permissions` (check and request
for each grant) and verifies the input hook by counting events: once Accessibility and Input
Monitoring are granted and the mouse has moved, "events seen" climbs above zero. The listener
gives no error when it is not trusted, which is why the count matters more than the checkbox.
Screen Recording only takes effect after the app is restarted; the checklist says so.

## Development builds

TCC ties a grant to the app's code signature. An unsigned debug build gets a new identity on
every rebuild and loses its grants. Ad-hoc sign dev builds with a stable identifier so the grants
survive:

```sh
codesign --force --deep --sign - target/debug/bundle/macos/Handoff.app
```

Release builds will be signed with a Developer ID and notarised (M4).

## Info.plist

Accessibility, Input Monitoring and Screen Recording have no usage-description keys; macOS
prompts on first use. Nothing is needed in Info.plist for them.
