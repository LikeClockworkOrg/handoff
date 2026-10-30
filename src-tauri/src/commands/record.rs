use super::err;
use crate::state::{AppState, CurrentRun, StoreSink};
use handoff_capture::{now_ms, ExclusionSet, Session, SessionConfig, StatusEvent};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

#[derive(Debug, Clone, Serialize)]
pub struct RecordingInfo {
    pub run_id: i64,
    pub task_id: i64,
    pub task_name: String,
    pub status: StatusEvent,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunSummary {
    pub run_id: i64,
    pub task_id: i64,
    pub task_name: String,
    pub active_ms: i64,
    pub paused_ms: i64,
    pub frames: i64,
    pub events: u64,
}

#[tauri::command]
pub fn start_recording(app: AppHandle, task_name: String) -> Result<RecordingInfo, String> {
    start_task(&app, &task_name)
}

/// Start recording `task_name`. Shared by the Record button and the menu bar, which also tells
/// the window (`recording-started`) so it shows the recording.
pub fn start_task(app: &AppHandle, task_name: &str) -> Result<RecordingInfo, String> {
    let state = app.state::<AppState>();
    let task_name = task_name.trim().to_string();
    if task_name.is_empty() {
        return Err("Give the task a name first.".into());
    }
    if state.session.lock().unwrap().is_some() {
        return Err("A recording is already running.".into());
    }
    let missing = state
        .storage_unavailable
        .clone()
        .or_else(|| (!state.data_dir.is_dir()).then(|| state.data_dir.clone()));
    if let Some(missing) = &missing {
        return Err(format!(
            "Recordings are kept in {}, which is not reachable. Connect the drive and reopen \
             Handoff, or choose another location in Settings.",
            missing.display()
        ));
    }

    let now = now_ms();
    let (task, run, cfg) = {
        let store = state.store.lock().unwrap();
        let task = store.get_or_create_task(&task_name, now).map_err(err)?;
        let run = store.start_run(task.id, now).map_err(err)?;
        let rules = store.list_exclusions().map_err(err)?;
        let mut cfg = SessionConfig::new(
            run.id,
            store.run_dir(run.id),
            ExclusionSet::from_store(&rules, Some(task.id)),
        );
        cfg.capture_typed_text = store
            .setting("capture_typed_text")
            .map_err(err)?
            .as_deref()
            == Some("true");
        cfg.whole_screen = store.setting("screenshot_area").map_err(err)?.as_deref() == Some("screen");
        (task, run, cfg)
    };

    let sink = StoreSink {
        store: state.store.clone(),
        app: app.clone(),
    };
    let session = Session::start(cfg, sink).map_err(err)?;
    hide_from_capture(app, true);
    let status = session.status();
    *state.session.lock().unwrap() = Some(session);
    *state.current.lock().unwrap() = Some(CurrentRun {
        run_id: run.id,
        task_id: task.id,
        task_name: task.name.clone(),
    });
    tracing::info!(run = run.id, task = task.id, "recording started");
    let info = RecordingInfo {
        run_id: run.id,
        task_id: task.id,
        task_name: task.name,
        status,
    };
    if let Err(e) = app.emit("recording-started", &info) {
        tracing::warn!(error = %e, "emit recording-started");
    }
    crate::tray::refresh(app);
    crate::tray::prepare_note(app);
    crate::shortcut::watch_while_recording(app);
    Ok(info)
}

#[tauri::command]
pub fn pause_recording(state: State<AppState>) -> Result<(), String> {
    match state.session.lock().unwrap().as_ref() {
        Some(s) => {
            s.pause();
            Ok(())
        }
        None => Err("Nothing is recording.".into()),
    }
}

#[tauri::command]
pub fn resume_recording(state: State<AppState>) -> Result<(), String> {
    match state.session.lock().unwrap().as_ref() {
        Some(s) => {
            s.resume();
            Ok(())
        }
        None => Err("Nothing is recording.".into()),
    }
}

#[tauri::command]
pub fn stop_recording(app: AppHandle) -> Result<RunSummary, String> {
    stop_current(&app)?.ok_or_else(|| "Nothing is recording.".to_string())
}

#[tauri::command]
pub fn recording_status(state: State<AppState>) -> Option<RecordingInfo> {
    let session = state.session.lock().unwrap();
    let current = state.current.lock().unwrap();
    match (session.as_ref(), current.as_ref()) {
        (Some(s), Some(c)) => Some(RecordingInfo {
            run_id: c.run_id,
            task_id: c.task_id,
            task_name: c.task_name.clone(),
            status: s.status(),
        }),
        _ => None,
    }
}

/// While recording, Handoff's own window is left out of screen captures (its own frames, and
/// any other app's), so it never appears behind the work in a guide. macOS and Windows honour
/// this; elsewhere it does nothing. HANDOFF_SHOW_IN_CAPTURE=1 keeps it visible, for
/// scripts/readme-shots.sh, which screenshots Handoff while it records.
fn hide_from_capture<R: Runtime>(app: &AppHandle<R>, hide: bool) {
    if std::env::var_os("HANDOFF_SHOW_IN_CAPTURE").is_some() {
        return;
    }
    if let Some(w) = app.get_webview_window("main") {
        if let Err(e) = w.set_content_protected(hide) {
            tracing::warn!(error = %e, "content protection");
        }
    }
}

/// Stop the active session (if any), close the run in the store and return its summary.
/// Shared by the Stop button and the tray's Quit.
pub fn stop_current<R: Runtime>(app: &AppHandle<R>) -> Result<Option<RunSummary>, String> {
    let state = app.state::<AppState>();
    let session = state.session.lock().unwrap().take();
    let current = state.current.lock().unwrap().take();
    let (Some(session), Some(current)) = (session, current) else {
        return Ok(None);
    };
    let status = session.stop();
    hide_from_capture(app, false);
    let mut store = state.store.lock().unwrap();
    let run = store.end_run(current.run_id, now_ms()).map_err(err)?;
    let frames = store.frame_count(run.id).map_err(err)?;
    drop(store);
    tracing::info!(run = run.id, frames, "recording stopped");
    // After the run is closed, so the menu's "usually takes" includes it.
    crate::tray::recording_stopped(app);
    crate::tray::close_note(app);
    Ok(Some(RunSummary {
        run_id: run.id,
        task_id: current.task_id,
        task_name: current.task_name,
        active_ms: run.active_ms().unwrap_or(0),
        paused_ms: run.paused_ms,
        frames,
        events: status.events,
    }))
}
