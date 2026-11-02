//! The menu bar icon (the notification area on Windows and Linux) and its menu: start a recording
//! of a recent task, add a note, pause, stop, without the window in the way. The menu follows the
//! recording: rebuilt when its state changes, with the elapsed time beside the icon on macOS.

use crate::commands::library::list_tasks;
use crate::commands::record::{start_task, stop_current};
use crate::state::AppState;
use handoff_capture::{CaptureState, StatusEvent};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::image::Image;
use tauri::menu::{IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
use tauri::{App, AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};

const ICON_IDLE: &[u8] = include_bytes!("../icons/tray/idle.png");
const ICON_RECORDING: &[u8] = include_bytes!("../icons/tray/recording.png");
const ICON_PAUSED: &[u8] = include_bytes!("../icons/tray/paused.png");

/// Recent tasks offered under Record.
const RECENT: usize = 6;

/// What the icon and menu show, so a status event only rebuilds them when this changes.
#[derive(Debug, Clone, PartialEq)]
enum Shown {
    Idle,
    Recording(String),
    Paused { task: String, user: bool, why: Option<String> },
}

static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);
/// Active time at the latest status, when it arrived, and whether the clock was running.
static CLOCK: Mutex<Option<(i64, Instant, bool)>> = Mutex::new(None);
static TICKING: AtomicBool = AtomicBool::new(false);
/// The app in front when the note window opened, to go back to when it closes.
static BEFORE_NOTE: Mutex<Option<i32>> = Mutex::new(None);

/// Process id of the app in front, if it is not Handoff.
pub(crate) fn front_app() -> Option<i32> {
    #[cfg(target_os = "macos")]
    {
        let app = objc2_app_kit::NSWorkspace::sharedWorkspace().frontmostApplication()?;
        let pid = app.processIdentifier();
        (pid != std::process::id() as i32).then_some(pid)
    }
    #[cfg(not(target_os = "macos"))]
    None
}

/// Process id of the running app with this name ("Safari"), if there is one (macOS).
pub(crate) fn app_named(name: &str) -> Option<i32> {
    #[cfg(target_os = "macos")]
    {
        let apps = objc2_app_kit::NSWorkspace::sharedWorkspace().runningApplications();
        apps.iter()
            .find(|a| a.localizedName().is_some_and(|n| n.to_string().eq_ignore_ascii_case(name)))
            .map(|a| a.processIdentifier())
            .filter(|pid| *pid != std::process::id() as i32)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = name;
        None
    }
}

/// Bring the app with this process id to the front (macOS; elsewhere nothing).
pub(crate) fn activate_app<R: Runtime>(app: &AppHandle<R>, pid: i32) {
    let _ = app.run_on_main_thread(move || {
        #[cfg(target_os = "macos")]
        {
            use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};
            if let Some(prev) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) {
                prev.activateWithOptions(NSApplicationActivationOptions::empty());
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = pid;
    });
}

/// The note was saved or dismissed: back to the app the person was working in.
#[tauri::command]
pub fn note_closed(app: AppHandle) {
    let Some(pid) = BEFORE_NOTE.lock().unwrap().take() else { return };
    let _ = app.run_on_main_thread(move || {
        #[cfg(target_os = "macos")]
        {
            use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};
            if let Some(prev) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) {
                prev.activateWithOptions(NSApplicationActivationOptions::empty());
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = pid;
    });
}

pub fn build(app: &App) -> tauri::Result<()> {
    let menu = menu(app.handle(), &Shown::Idle)?;
    TrayIconBuilder::with_id("main")
        .icon(Image::from_bytes(ICON_IDLE)?)
        .icon_as_template(true)
        .menu(&menu)
        .show_menu_on_left_click(true)
        .tooltip("Handoff")
        .on_menu_event(|app, event| on_menu(app, event.id.as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let tauri::tray::TrayIconEvent::Click { .. } = event {
                let app = tray.app_handle().clone();
                std::thread::spawn(move || wake_hot_keys_after_menu(app));
            }
        })
        .build(app)?;
    *SHOWN.lock().unwrap() = Some(Shown::Idle);
    Ok(())
}

/// Wake the hot keys (see [`wake_hot_keys`]) once the menu has closed. Activating Handoff while
/// its menu is open closes the menu at once: in 0.3.0 the menu flashed and vanished on every
/// click. Tasks queued for the main thread run even while a menu is open, in the event-tracking
/// run loop mode, so each try checks that mode and the next try comes a moment later.
fn wake_hot_keys_after_menu<R: Runtime>(app: AppHandle<R>) {
    // The click event can come before the menu opens: give it time to open first.
    std::thread::sleep(Duration::from_millis(300));
    // Up to ten minutes with the menu open; after that the hot keys wait for the next click.
    for _ in 0..2400 {
        let (tx, rx) = std::sync::mpsc::channel();
        if app.run_on_main_thread(move || {
            let _ = tx.send(wake_hot_keys());
        }).is_err()
        {
            return;
        }
        if rx.recv_timeout(Duration::from_secs(5)) == Ok(true) {
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// After the menu bar menu has been open, macOS withholds Handoff's hot keys (the shortcuts)
/// until the app is next activated. The click on the menu counts as the person turning to
/// Handoff, so activating it now is allowed: activate and hand straight back to the app that was
/// in front, without bringing any window forward. Returns false, doing nothing, while a menu is
/// open (activating would close it), so the caller tries again.
fn wake_hot_keys() -> bool {
    #[cfg(target_os = "macos")]
    if let Some(mtm) = objc2::MainThreadMarker::new() {
        use objc2_app_kit::{NSApplication, NSApplicationActivationOptions, NSEventTrackingRunLoopMode, NSWorkspace};
        use objc2_foundation::NSRunLoop;
        let tracking = NSRunLoop::currentRunLoop()
            .currentMode()
            .is_some_and(|mode| &*mode == unsafe { NSEventTrackingRunLoopMode });
        if tracking {
            return false;
        }
        let ns = NSApplication::sharedApplication(mtm);
        if ns.isActive() {
            return true;
        }
        let previous = NSWorkspace::sharedWorkspace().frontmostApplication();
        #[allow(deprecated)]
        ns.activateIgnoringOtherApps(true);
        if let Some(previous) = previous {
            previous.activateWithOptions(NSApplicationActivationOptions::empty());
        }
    }
    true
}

fn shown<R: Runtime>(app: &AppHandle<R>) -> (Shown, Option<StatusEvent>) {
    let state = app.state::<AppState>();
    let status = state.session.lock().unwrap().as_ref().map(|s| s.status());
    let task = state.current.lock().unwrap().as_ref().map(|c| c.task_name.clone());
    let shown = match (&status, task) {
        (Some(s), Some(task)) => match s.state {
            CaptureState::PausedByUser => Shown::Paused { task, user: true, why: None },
            CaptureState::PausedByExclusion => Shown::Paused { task, user: false, why: s.excluded_by.clone() },
            CaptureState::Stopped => Shown::Idle,
            CaptureState::Recording => Shown::Recording(task),
        },
        _ => Shown::Idle,
    };
    (shown, status)
}

/// Bring the icon and menu up to date with the recording.
pub fn refresh<R: Runtime>(app: &AppHandle<R>) {
    let (now, status) = shown(app);
    if let Some(s) = &status {
        *CLOCK.lock().unwrap() = Some((s.elapsed_active_ms, Instant::now(), s.state == CaptureState::Recording));
    }
    apply(app, now);
}

/// A status from the capture session: the clock, and the menu when the state changed.
///
/// This runs on the capture thread, and menu changes run on the main thread. Stop waits on the
/// main thread for the capture thread to finish, so the menu is updated from a task instead:
/// updating it here would leave each thread waiting for the other.
pub fn on_status<R: Runtime>(app: &AppHandle<R>, status: &StatusEvent) {
    *CLOCK.lock().unwrap() = Some((status.elapsed_active_ms, Instant::now(), status.state == CaptureState::Recording));
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let (now, _) = shown(&app);
        if SHOWN.lock().unwrap().as_ref() != Some(&now) {
            apply(&app, now);
        }
    });
}

pub fn recording_stopped<R: Runtime>(app: &AppHandle<R>) {
    *CLOCK.lock().unwrap() = None;
    apply(app, Shown::Idle);
}

fn apply<R: Runtime>(app: &AppHandle<R>, now: Shown) {
    let Some(tray) = app.tray_by_id("main") else { return };
    let result = (|| -> tauri::Result<()> {
        tray.set_menu(Some(menu(app, &now)?))?;
        let (icon, template, tip) = match &now {
            Shown::Idle => (ICON_IDLE, true, "Handoff".to_string()),
            Shown::Recording(t) => (ICON_RECORDING, false, format!("Handoff: recording {t}")),
            Shown::Paused { task, .. } => (ICON_PAUSED, true, format!("Handoff: paused, {task}")),
        };
        tray.set_icon(Some(Image::from_bytes(icon)?))?;
        tray.set_icon_as_template(template)?;
        tray.set_tooltip(Some(&tip))?;
        if now == Shown::Idle {
            tray.set_title(None::<&str>)?;
        }
        Ok(())
    })();
    if let Err(e) = result {
        tracing::warn!(error = %e, "updating the menu bar");
    }
    let recording = now != Shown::Idle;
    *SHOWN.lock().unwrap() = Some(now);
    if recording && !TICKING.swap(true, Ordering::SeqCst) {
        let app = app.clone();
        std::thread::spawn(move || tick(app));
    }
}

/// The elapsed active time beside the icon (macOS shows a tray title; elsewhere it is ignored).
fn tick<R: Runtime>(app: AppHandle<R>) {
    loop {
        std::thread::sleep(Duration::from_secs(1));
        if SHOWN.lock().unwrap().as_ref().is_none_or(|s| *s == Shown::Idle) {
            break;
        }
        let ms = match *CLOCK.lock().unwrap() {
            Some((ms, at, true)) => ms + at.elapsed().as_millis() as i64,
            Some((ms, _, false)) => ms,
            None => continue,
        };
        if let Some(tray) = app.tray_by_id("main") {
            let _ = tray.set_title(Some(&format!(" {}", clock(ms))));
        }
    }
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_title(None::<&str>);
    }
    TICKING.store(false, Ordering::SeqCst);
}

fn clock(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

fn menu<R: Runtime>(app: &AppHandle<R>, now: &Shown) -> tauri::Result<Menu<R>> {
    let sep = || PredefinedMenuItem::separator(app);
    let item = |id: &str, text: &str, enabled: bool, keys: Option<&str>| MenuItem::with_id(app, id, text, enabled, keys);
    let mut items: Vec<Box<dyn IsMenuItem<R>>> = Vec::new();
    match now {
        Shown::Idle => {
            let tasks = list_tasks(app.state::<AppState>()).unwrap_or_default();
            let mut recent: Vec<_> = tasks.into_iter().filter(|t| t.runs > 0).collect();
            recent.sort_by_key(|t| std::cmp::Reverse(t.last_run_at));
            recent.truncate(RECENT);
            if let Some(first) = recent.first() {
                items.push(Box::new(item(&format!("record:{}", first.task.id), &format!("Record “{}”", first.task.name), true, None)?));
            }
            if recent.len() > 1 {
                let others = recent[1..]
                    .iter()
                    .map(|t| item(&format!("record:{}", t.task.id), &format!("{}  ({})", t.task.name, t.summary), true, None))
                    .collect::<tauri::Result<Vec<_>>>()?;
                let refs: Vec<&dyn IsMenuItem<R>> = others.iter().map(|i| i as &dyn IsMenuItem<R>).collect();
                items.push(Box::new(Submenu::with_items(app, "Record another task", true, &refs)?));
            }
            items.push(Box::new(item("new", "New task…", true, None)?));
            items.push(Box::new(sep()?));
            items.push(Box::new(item("show", "Open Handoff", true, None)?));
            items.push(Box::new(item("settings", "Settings…", true, None)?));
        }
        Shown::Recording(task) | Shown::Paused { task, .. } => {
            let line = match now {
                Shown::Paused { why: Some(why), .. } => format!("Paused: {why} is excluded"),
                Shown::Paused { .. } => format!("Paused: {task}"),
                _ => format!("Recording: {task}"),
            };
            items.push(Box::new(item("status", &line, false, None)?));
            items.push(Box::new(sep()?));
            items.push(Box::new(item("note", "Add a note…", true, Some("Ctrl+Alt+N"))?));
            match now {
                Shown::Paused { user: true, .. } => items.push(Box::new(item("resume", "Resume", true, None)?)),
                // Paused by an excluded window: it resumes by itself when that window goes.
                Shown::Paused { user: false, .. } => items.push(Box::new(item("pause", "Pause", false, None)?)),
                _ => items.push(Box::new(item("pause", "Pause", true, None)?)),
            }
            items.push(Box::new(item("stop", "Stop", true, Some("CmdOrCtrl+Shift+R"))?));
            items.push(Box::new(item("stop-review", "Stop and review", true, None)?));
            items.push(Box::new(sep()?));
            items.push(Box::new(item("show", "Open Handoff", true, None)?));
        }
    }
    items.push(Box::new(sep()?));
    items.push(Box::new(item("quit", "Quit Handoff", true, None)?));
    let refs: Vec<&dyn IsMenuItem<R>> = items.iter().map(|b| b.as_ref()).collect();
    Menu::with_items(app, &refs)
}

fn on_menu(app: &AppHandle, id: &str) {
    let state = app.state::<AppState>();
    match id {
        "show" => show_main(app),
        "settings" => open_tab(app, "settings"),
        "new" => open_tab(app, "record"),
        "note" => open_note(app, false),
        "pause" | "resume" => {
            if let Some(s) = state.session.lock().unwrap().as_ref() {
                if id == "pause" { s.pause() } else { s.resume() }
            }
        }
        "stop" | "stop-review" => match stop_current(app) {
            Ok(Some(summary)) => {
                let _ = app.emit("recording-finished", &summary);
                if id == "stop-review" {
                    show_main(app);
                    let _ = app.emit("open-review", summary.run_id);
                }
            }
            Ok(None) => {}
            Err(e) => tracing::warn!(error = %e, "stop from the menu bar"),
        },
        "quit" => {
            if let Err(e) = stop_current(app) {
                tracing::warn!(error = %e, "stopping recording on quit");
            }
            app.exit(0);
        }
        _ => {
            let Some(task_id) = id.strip_prefix("record:").and_then(|n| n.parse::<i64>().ok()) else { return };
            let name = state.store.lock().unwrap().task(task_id).ok().map(|t| t.name);
            let Some(name) = name else { return };
            if let Err(e) = start_task(app, &name) {
                // Say why in the window: a drive that is not connected, say.
                open_tab(app, "record");
                let _ = app.emit("tray-error", e);
            }
        }
    }
}

fn open_tab<R: Runtime>(app: &AppHandle<R>, tab: &str) {
    show_main(app);
    let _ = app.emit("open-tab", tab);
}

fn build_note<R: Runtime>(app: &AppHandle<R>, visible: bool) -> tauri::Result<tauri::WebviewWindow<R>> {
    let protect = std::env::var_os("HANDOFF_SHOW_IN_CAPTURE").is_none();
    let w = WebviewWindowBuilder::new(app, "note", WebviewUrl::App("index.html?view=note".into()))
        .title("Note")
        .inner_size(460.0, 300.0)
        .resizable(false)
        .always_on_top(true)
        .center()
        .visible(visible)
        .content_protected(protect)
        .build()?;
    Ok(w)
}

/// Load the note window, hidden, when a recording starts, so it is ready to type in the moment
/// it is asked for. A new window takes a second or two to load its page.
pub fn prepare_note<R: Runtime>(app: &AppHandle<R>) {
    if app.get_webview_window("note").is_some() {
        return;
    }
    // Not on the thread that started the recording: building a window from a command handler
    // can wait on the main thread.
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = build_note(&app, false) {
            tracing::warn!(error = %e, "note window");
        }
    });
}

/// The note window goes with the recording.
pub fn close_note<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window("note") {
        let _ = w.destroy();
    }
}

/// A small window for a note about this moment. Like the main window it is left out of screen
/// captures, so it never appears in a recording.
///
/// `needs_click`: the shortcut was caught by the input tap rather than delivered as a hot key
/// (see shortcut.rs). macOS then shows the window but keeps the keyboard where it was until the
/// person clicks, so the window says so.
pub fn open_note<R: Runtime>(app: &AppHandle<R>, needs_click: bool) {
    if app.state::<AppState>().session.lock().unwrap().is_none() {
        show_main(app);
        return;
    }
    if let Some(pid) = front_app() {
        *BEFORE_NOTE.lock().unwrap() = Some(pid);
    }
    if let Some(w) = app.get_webview_window("note") {
        let _ = w.show();
        let _ = w.emit("note-opened", needs_click);
        let _ = w.set_focus();
        return;
    }
    match build_note(app, true) {
        Ok(w) => {
            let _ = w.set_focus();
        }
        Err(e) => tracing::warn!(error = %e, "note window"),
    }
}

pub fn show_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

#[cfg(test)]
mod tests {
    use super::clock;

    #[test]
    fn clock_reads_like_the_record_screen() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(252_000), "4:12");
        assert_eq!(clock(3_725_000), "1:02:05");
    }
}
