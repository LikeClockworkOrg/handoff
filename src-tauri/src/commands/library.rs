use super::err;
use crate::state::AppState;
use handoff_analyze::duration::{self, DurationStats};
use handoff_store::{Run, RunStatus, Task};
use serde::Serialize;
use tauri::State;

#[derive(Debug, Clone, Serialize)]
pub struct TaskSummary {
    pub task: Task,
    pub runs: usize,
    pub last_run_at: Option<i64>,
    pub stats: Option<DurationStats>,
    /// Ready-made wording for the Library card.
    pub summary: String,
}

#[tauri::command]
pub fn list_tasks(state: State<AppState>) -> Result<Vec<TaskSummary>, String> {
    let store = state.store.lock().unwrap();
    let mut out = Vec::new();
    for task in store.list_tasks().map_err(err)? {
        let runs = store.runs_for_task(task.id).map_err(err)?;
        let durations = store.final_durations(task.id).map_err(err)?;
        let stats = duration::stats(&durations);
        let summary = match &stats {
            Some(s) => duration::summary_line(s),
            None if runs.is_empty() => "not recorded yet".to_string(),
            None => "no finished runs yet".to_string(),
        };
        out.push(TaskSummary {
            last_run_at: runs.first().map(|r| r.started_at),
            runs: runs.len(),
            task,
            stats,
            summary,
        });
    }
    Ok(out)
}

#[tauri::command]
pub fn list_runs(state: State<AppState>, task_id: i64) -> Result<Vec<Run>, String> {
    state.store.lock().unwrap().runs_for_task(task_id).map_err(err)
}

/// Mark a reviewed run as final so it counts toward "usually takes".
#[tauri::command]
pub fn finalize_run(state: State<AppState>, run_id: i64) -> Result<(), String> {
    state
        .store
        .lock()
        .unwrap()
        .set_run_status(run_id, RunStatus::Final)
        .map_err(err)
}

/// Delete a run and its frame files.
#[tauri::command]
pub fn delete_run(state: State<AppState>, run_id: i64) -> Result<(), String> {
    let store = state.store.lock().unwrap();
    let dir = store.run_dir(run_id);
    store.delete_run(run_id).map_err(err)?;
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(err)?;
    }
    Ok(())
}
