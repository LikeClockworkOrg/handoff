use super::err;
use crate::state::AppState;
use handoff_analyze::{idle_gaps, Gap};
use handoff_store::{AppUsage, Frame, Pause, Run, Store, Task, TitleUsage};
use serde::Serialize;
use tauri::State;

/// Gaps shorter than this are reading time, not a break.
const IDLE_THRESHOLD_MS: i64 = 5 * 60 * 1000;

#[derive(Debug, Clone, Serialize)]
pub struct FrameView {
    #[serde(flatten)]
    pub frame: Frame,
    /// Absolute path, for the asset protocol in the UI.
    pub abs_path: String,
    /// Areas blurred in exports because their text holds a personal detail.
    pub masks: Vec<handoff_store::FrameMask>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunDetail {
    pub run: Run,
    pub task: Task,
    pub frames: Vec<FrameView>,
    pub apps: Vec<AppUsage>,
    /// Window titles that will appear in the guide and playbook.
    pub titles: Vec<TitleUsage>,
    pub pauses: Vec<Pause>,
    pub idle_gaps: Vec<Gap>,
    pub events: usize,
    pub active_ms: i64,
    /// "usually takes 14 min (9 to 22), 5 runs" over the task's counted runs, when there are any.
    pub usually: Option<String>,
}

fn detail(store: &Store, run_id: i64) -> Result<RunDetail, String> {
    let run = store.run(run_id).map_err(err)?;
    let task = store.task(run.task_id).map_err(err)?;
    let dir = store.run_dir(run_id);
    let masks = store.frame_masks(run_id).map_err(err)?;
    let frames: Vec<FrameView> = store
        .frames(run_id)
        .map_err(err)?
        .into_iter()
        .map(|f| FrameView {
            abs_path: dir.join(&f.path).display().to_string(),
            masks: masks.iter().filter(|m| m.frame_id == f.id).cloned().collect(),
            frame: f,
        })
        .collect();
    let events = store.events(run_id).map_err(err)?;
    let pauses = store.pauses(run_id).map_err(err)?;
    let covered: Vec<(i64, i64)> = pauses
        .iter()
        .filter_map(|p| p.ended_at.map(|e| (p.started_at, e)))
        .collect();
    let idle = match run.ended_at {
        Some(end) => {
            let mut ts: Vec<i64> = frames.iter().map(|f| f.frame.ts).collect();
            ts.extend(events.iter().map(|e| e.ts));
            idle_gaps(ts, run.started_at, end, IDLE_THRESHOLD_MS, &covered)
        }
        None => Vec::new(),
    };
    let usually = handoff_analyze::duration::stats(&store.final_durations(task.id).map_err(err)?)
        .map(|s| handoff_analyze::duration::summary_line(&s));
    Ok(RunDetail {
        apps: store.apps_in_run(run_id).map_err(err)?,
        titles: store.titles_in_run(run_id).map_err(err)?,
        active_ms: run.active_ms().unwrap_or(0),
        run,
        task,
        frames,
        pauses,
        idle_gaps: idle,
        events: events.len(),
        usually,
    })
}

#[tauri::command]
pub fn run_detail(state: State<AppState>, run_id: i64) -> Result<RunDetail, String> {
    detail(&state.store.lock().unwrap(), run_id)
}

/// Blank a window title throughout a recording, so it stays out of the guide.
#[tauri::command]
pub fn clear_title(state: State<AppState>, run_id: i64, title: String) -> Result<RunDetail, String> {
    let mut store = state.store.lock().unwrap();
    store.clear_title(run_id, &title).map_err(err)?;
    detail(&store, run_id)
}

/// Remove every screenshot and event of one app from a recording, files included.
#[tauri::command]
pub fn purge_app(state: State<AppState>, run_id: i64, app: String) -> Result<RunDetail, String> {
    let mut store = state.store.lock().unwrap();
    let dir = store.run_dir(run_id);
    let paths = store.purge_app(run_id, &app).map_err(err)?;
    for p in paths {
        let _ = std::fs::remove_file(dir.join(p));
    }
    tracing::info!(run = run_id, app = %app, "purged app from run");
    detail(&store, run_id)
}

#[tauri::command]
pub fn delete_frame(
    state: State<AppState>,
    run_id: i64,
    frame_id: i64,
) -> Result<RunDetail, String> {
    let store = state.store.lock().unwrap();
    let frame = store.frame(frame_id).map_err(err)?;
    if frame.run_id != run_id {
        return Err("That screenshot belongs to another recording.".into());
    }
    if let Some(path) = store.delete_frame(frame_id).map_err(err)? {
        let _ = std::fs::remove_file(store.run_dir(run_id).join(path));
    }
    detail(&store, run_id)
}

/// Turn an idle gap into a pause so it stops counting toward the duration.
#[tauri::command]
pub fn mark_pause(
    state: State<AppState>,
    run_id: i64,
    start: i64,
    end: i64,
) -> Result<RunDetail, String> {
    let mut store = state.store.lock().unwrap();
    store
        .add_closed_pause(run_id, start, end, "idle")
        .map_err(err)?;
    detail(&store, run_id)
}

#[tauri::command]
pub fn remove_pause(
    state: State<AppState>,
    run_id: i64,
    pause_id: i64,
) -> Result<RunDetail, String> {
    let mut store = state.store.lock().unwrap();
    store.remove_pause(run_id, pause_id).map_err(err)?;
    detail(&store, run_id)
}

/// Show (`active` false) or blur again an area blurred automatically.
#[tauri::command]
pub fn set_mask_active(state: State<AppState>, run_id: i64, mask_id: i64, active: bool) -> Result<RunDetail, String> {
    let store = state.store.lock().unwrap();
    if !store.frame_masks(run_id).map_err(err)?.iter().any(|m| m.id == mask_id) {
        return Err("That area belongs to another recording.".into());
    }
    store.set_frame_mask_active(mask_id, active).map_err(err)?;
    detail(&store, run_id)
}

/// Pixelate a rectangle of a screenshot (image pixel coordinates) and forget its OCR text.
#[tauri::command]
pub fn blur_frame_region(
    state: State<AppState>,
    run_id: i64,
    frame_id: i64,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
) -> Result<RunDetail, String> {
    let store = state.store.lock().unwrap();
    let frame = store.frame(frame_id).map_err(err)?;
    if frame.run_id != run_id {
        return Err("That screenshot belongs to another recording.".into());
    }
    if w < 4 || h < 4 {
        return Err("Drag a larger area to hide.".into());
    }
    let path = store.run_dir(run_id).join(&frame.path);
    let mut img = image::open(&path).map_err(err)?.to_rgba8();
    handoff_export::annotate::pixelate(&mut img, x, y, w, h);
    img.save(&path).map_err(err)?;
    store.set_frame_redacted(frame_id).map_err(err)?;
    detail(&store, run_id)
}
