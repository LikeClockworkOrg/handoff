//! The handover pack: the tasks someone is taking over, exported together into one folder with
//! an overview of how long each takes, how often it is done and what it needs.

use super::err;
use crate::state::AppState;
use handoff_analyze::duration::{cadence, summary_line};
use handoff_analyze::procedure::Procedure;
use handoff_export::pack::{write_pack, PackResult, PackTask};
use handoff_store::{Store, Task};
use std::path::Path;
use tauri::State;

fn long_date(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|d| d.with_timezone(&chrono::Local).format("%-d %b %Y").to_string())
        .unwrap_or_default()
}

/// Apps in the order they first come up, once each.
fn apps<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in names.filter(|n| !n.is_empty()) {
        if !out.iter().any(|o| o == n) {
            out.push(n.to_string());
        }
    }
    out
}

/// Export one task into the pack: its procedure when one is built from two or more recordings,
/// otherwise its latest written guide. `None` when it has no written guide.
fn pack_task(store: &Store, task: &Task, dir: &Path, typed: bool, brand: &handoff_export::brand::Brand) -> Result<Option<PackTask>, String> {
    let mut finished: Vec<_> = store.runs_for_task(task.id).map_err(err)?.into_iter().filter(|r| r.ended_at.is_some()).collect();
    finished.sort_by_key(|r| std::cmp::Reverse(r.started_at));
    let mut latest = None;
    for r in &finished {
        let steps = handoff_export::prepare_steps(store.steps(r.id).map_err(err)?);
        if !steps.is_empty() {
            latest = Some((r, steps));
            break;
        }
    }
    let Some((latest, latest_steps)) = latest else { return Ok(None) };
    let procedure: Option<Procedure> = store
        .procedure(task.id)
        .map_err(err)?
        .and_then(|(_, json)| serde_json::from_str(&json).ok())
        .filter(|p: &Procedure| p.runs.len() >= 2);
    let (result, recordings, apps) = match &procedure {
        Some(p) => (
            super::procedure::write_procedure(store, task.id, dir, brand)?,
            p.runs.len(),
            apps(p.steps.iter().map(|s| s.app.as_str())),
        ),
        None => (
            super::analyze::write_run(store, latest.id, dir, typed, brand)?,
            1,
            apps(latest_steps.iter().map(|s| s.app.as_str())),
        ),
    };
    let folder = Path::new(&result.dir).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let durations = store.final_durations(task.id).map_err(err)?;
    let starts: Vec<i64> = finished.iter().map(|r| r.started_at).collect();
    Ok(Some(PackTask {
        name: task.name.clone(),
        folder,
        recordings,
        usually: handoff_analyze::stats(&durations).map(|s| summary_line(&s)),
        cadence: cadence(&starts).map(String::from),
        last_done: finished.first().map(|r| long_date(r.started_at)),
        apps,
        // Written by the model: redacted like the rest of an export.
        prerequisites: latest.prerequisites.iter().map(|p| handoff_analyze::redact::scrub(p)).collect(),
    }))
}

/// Export the chosen tasks into `dest/handover-<date>/`: each task's guide in its own folder,
/// with the overview (`index.html`, `handover.md`), `handover.pdf` and `pack.json`.
#[tauri::command]
pub fn export_pack(state: State<AppState>, task_ids: Vec<i64>, dest: String, title: Option<String>, brand: Option<i64>) -> Result<PackResult, String> {
    if task_ids.is_empty() {
        return Err("Choose at least one task for the pack.".into());
    }
    let store = state.store.lock().unwrap();
    let brand = super::brand::resolve(&store, brand);
    let today = chrono::Local::now();
    let base = format!("handover-{}", today.format("%Y-%m-%d"));
    let mut dir = Path::new(&dest).join(&base);
    let mut n = 2;
    while dir.exists() {
        dir = Path::new(&dest).join(format!("{base}-{n}"));
        n += 1;
    }
    std::fs::create_dir_all(&dir).map_err(err)?;
    let typed = store.setting("capture_typed_text").map_err(err)?.as_deref() == Some("true");
    let mut tasks = Vec::new();
    let mut left_out = Vec::new();
    for id in task_ids {
        let task = store.task(id).map_err(err)?;
        match pack_task(&store, &task, &dir, typed, &brand) {
            Ok(Some(t)) => tasks.push(t),
            Ok(None) => left_out.push(format!("{}: no written guide yet", task.name)),
            Err(e) => left_out.push(format!("{}: {e}", task.name)),
        }
    }
    if tasks.is_empty() {
        let _ = std::fs::remove_dir_all(&dir);
        return Err("None of the chosen tasks has a written guide yet. Write one on a recording's Review screen first.".into());
    }
    let title = title.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).unwrap_or_else(|| "Handover".into());
    let result = write_pack(&dir, &title, &today.format("%-d %B %Y").to_string(), &tasks, &left_out, &brand).map_err(err)?;
    tracing::info!(tasks = result.tasks, left_out = left_out.len(), "handover pack exported");
    Ok(result)
}
