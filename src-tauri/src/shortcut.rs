//! Global shortcuts. Stop recording: Cmd+Shift+R on macOS, Ctrl+Shift+R elsewhere; pressed while
//! nothing is recording it just brings the window up. Add a note: Control+Option+N on macOS,
//! Ctrl+Alt+N elsewhere (Cmd+Shift+N is New Folder in Finder and a private window in browsers).

use crate::commands::record::stop_current;
use crate::tray::{open_note, show_main};
use std::sync::Mutex;
#[cfg(target_os = "macos")]
use std::time::Duration;
use std::time::Instant;
use tauri::{AppHandle, Emitter, Runtime};

/// When a shortcut last arrived through the system's hot-key events.
static LAST_HOTKEY: Mutex<Option<Instant>> = Mutex::new(None);
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

#[cfg(target_os = "macos")]
const MODS: Modifiers = Modifiers::SUPER.union(Modifiers::SHIFT);
#[cfg(not(target_os = "macos"))]
const MODS: Modifiers = Modifiers::CONTROL.union(Modifiers::SHIFT);

const NOTE_MODS: Modifiers = Modifiers::CONTROL.union(Modifiers::ALT);

pub fn stop_shortcut() -> Shortcut {
    Shortcut::new(Some(MODS), Code::KeyR)
}

pub fn note_shortcut() -> Shortcut {
    Shortcut::new(Some(NOTE_MODS), Code::KeyN)
}

pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            *LAST_HOTKEY.lock().unwrap() = Some(Instant::now());
            if shortcut.matches(MODS, Code::KeyR) {
                handle(app);
            } else if shortcut.matches(NOTE_MODS, Code::KeyN) {
                open_note(app, false);
            }
        })
        .build()
}

fn handle<R: Runtime>(app: &AppHandle<R>) {
    match stop_current(app) {
        Ok(Some(summary)) => {
            if let Err(e) = app.emit("recording-finished", &summary) {
                tracing::warn!(error = %e, "emit recording-finished");
            }
        }
        Ok(None) => {}
        Err(e) => tracing::warn!(error = %e, "stop via shortcut"),
    }
    show_main(app);
}

/// macOS stops delivering hot-key events to an app after its menu bar menu has been open, until
/// the app is next activated (re-registering does not help). Handoff's own input tap still sees
/// the keys: when one of these shortcuts goes by and the hot key has not arrived shortly after,
/// act on it from here. Both paths running is harmless: this one only acts when the other did
/// not. Stop works fully this way; a note window opened this way shows, but macOS gives it the
/// keyboard only after a click, because the key press was not delivered to Handoff.
///
/// Runs only while recording, like everything else that reads input: both shortcuts act on a
/// recording, and outside one the hot keys alone are enough.
#[cfg(target_os = "macos")]
pub fn watch_while_recording<R: Runtime>(app: &AppHandle<R>) {
    use crate::state::AppState;
    use handoff_capture::input::{self, InputEvent};
    use tauri::Manager;
    let input = input::subscribe();
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            let ev = match input.rx.recv_timeout(Duration::from_millis(500)) {
                Ok(ev) => ev,
                Err(input::RecvTimeoutError::Timeout) => {
                    if app.state::<AppState>().session.lock().unwrap().is_none() {
                        break; // the recording ended: unsubscribe
                    }
                    continue;
                }
                Err(_) => break,
            };
            let InputEvent::Key { key, modifiers, .. } = ev else { continue };
            let stop = key == "R" && modifiers == ["Cmd", "Shift"];
            let note = key == "N" && modifiers == ["Ctrl", "Option"];
            if !stop && !note {
                continue;
            }
            let pressed = Instant::now();
            std::thread::sleep(Duration::from_millis(250));
            if LAST_HOTKEY.lock().unwrap().is_some_and(|t| t >= pressed - Duration::from_millis(50)) {
                continue;
            }
            tracing::info!(shortcut = if stop { "stop" } else { "note" }, "hot key missed; acting on it from the input tap");
            if stop {
                handle(&app);
            } else {
                open_note(&app, true);
            }
        }
    });
}

#[cfg(not(target_os = "macos"))]
pub fn watch_while_recording<R: Runtime>(_app: &AppHandle<R>) {}

pub fn register<R: Runtime>(app: &AppHandle<R>) {
    for (name, s) in [("stop", stop_shortcut()), ("note", note_shortcut())] {
        match app.global_shortcut().register(s) {
            Ok(()) => tracing::info!(shortcut = name, "shortcut registered"),
            // Wayland sessions have no global shortcuts; the buttons and the menu still work.
            Err(e) => tracing::warn!(shortcut = name, error = %e, "shortcut unavailable"),
        }
    }
}

