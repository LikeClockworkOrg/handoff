//! Global "stop recording" shortcut: Cmd+Shift+R on macOS, Ctrl+Shift+R elsewhere. Pressing it
//! while nothing is recording just brings the window up.

use crate::commands::record::stop_current;
use crate::tray::show_main;
use tauri::{AppHandle, Emitter, Runtime};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

#[cfg(target_os = "macos")]
const MODS: Modifiers = Modifiers::SUPER.union(Modifiers::SHIFT);
#[cfg(not(target_os = "macos"))]
const MODS: Modifiers = Modifiers::CONTROL.union(Modifiers::SHIFT);

pub fn stop_shortcut() -> Shortcut {
    Shortcut::new(Some(MODS), Code::KeyR)
}

pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state() != ShortcutState::Pressed || !shortcut.matches(MODS, Code::KeyR) {
                return;
            }
            handle(app);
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

pub fn register<R: Runtime>(app: &AppHandle<R>) {
    match app.global_shortcut().register(stop_shortcut()) {
        Ok(()) => tracing::info!("stop shortcut registered"),
        // Wayland sessions have no global shortcuts; the Stop button still works.
        Err(e) => tracing::warn!(error = %e, "stop shortcut unavailable"),
    }
}
