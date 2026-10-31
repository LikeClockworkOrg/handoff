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
            None => "not counted yet".to_string(),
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

/// A search result, ready to show: where it is and a short piece of the text around the match.
#[derive(Debug, Clone, Serialize)]
pub struct SearchResult {
    pub task_id: i64,
    pub task_name: String,
    pub run_id: Option<i64>,
    /// "30 Oct, 14:05".
    pub date: Option<String>,
    pub kind: &'static str,
    /// From 1, for a step.
    pub step: Option<i64>,
    pub snippet: String,
    /// For a guide in the shared library: its folder, to follow it.
    pub path: Option<String>,
}

/// The guides, procedures and packs in the shared library folder, newest first.
#[tauri::command]
pub fn shared_guides(app: tauri::AppHandle, state: State<AppState>) -> Result<Vec<handoff_export::follow::SharedGuide>, String> {
    use tauri::Manager;
    let Some(root) = state.store.lock().unwrap().setting("shared_library").map_err(err)?.filter(|p| !p.is_empty()) else {
        return Ok(Vec::new());
    };
    let root = std::path::PathBuf::from(root);
    if !root.is_dir() {
        return Err(format!("The shared library folder is not there: {}. Is the drive connected?", root.display()));
    }
    // Their screenshots are shown when they are followed.
    let _ = app.asset_protocol_scope().allow_directory(&root, true);
    Ok(handoff_export::follow::list_shared(&root))
}

/// About this many characters either side of the first word found.
const SNIPPET: usize = 70;

/// The text around the first of `words` in `text`, on one line, with secrets redacted.
fn snippet(text: &str, words: &[String]) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = flat.to_lowercase();
    let at = words.iter().filter_map(|w| lower.find(w.as_str())).min().unwrap_or(0);
    // Character positions, so a cut never splits a letter.
    let start_char = lower[..at].chars().count().saturating_sub(SNIPPET);
    let chars: Vec<char> = flat.chars().collect();
    let end_char = (start_char + 2 * SNIPPET + 20).min(chars.len());
    let mut s: String = chars[start_char..end_char].iter().collect();
    // Start and end on whole words.
    if start_char > 0 {
        let from = s.find(' ').map(|i| i + 1).unwrap_or(0);
        s = format!("…{}", &s[from..]);
    }
    if end_char < chars.len() {
        let to = s.rfind(' ').unwrap_or(s.len());
        s = format!("{}…", &s[..to]);
    }
    handoff_analyze::redact::scrub(&s)
}

/// Search task names, steps, notes and the text read off screenshots.
#[tauri::command]
pub fn search(state: State<AppState>, query: String) -> Result<Vec<SearchResult>, String> {
    let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
    let (hits, shared) = {
        let store = state.store.lock().unwrap();
        (store.search(&query, 30).map_err(err)?, store.setting("shared_library").map_err(err)?.filter(|p| !p.is_empty()))
    };
    let date = |ms: i64| {
        chrono::DateTime::from_timestamp_millis(ms).map(|d| d.with_timezone(&chrono::Local).format("%-d %b, %H:%M").to_string())
    };
    // The shared library's guides too, after this computer's own.
    let mut shared_hits = Vec::new();
    if let Some(root) = shared.map(std::path::PathBuf::from).filter(|r| r.is_dir()) {
        for g in handoff_export::follow::list_shared(&root).into_iter().filter(|g| g.kind != "pack") {
            for (step, text) in handoff_export::follow::search_guide(std::path::Path::new(&g.dir), &query).into_iter().take(5) {
                shared_hits.push(SearchResult {
                    task_id: -1,
                    task_name: g.title.clone(),
                    run_id: None,
                    date: date(g.modified),
                    kind: "shared",
                    step: Some(step as i64),
                    snippet: snippet(&text, &words),
                    path: Some(g.dir.clone()),
                });
            }
        }
    }
    let mut out: Vec<SearchResult> = hits
        .into_iter()
        .map(|h| SearchResult {
            task_id: h.task_id,
            task_name: h.task_name,
            run_id: h.run_id,
            date: h.run_started_at.and_then(chrono::DateTime::from_timestamp_millis).map(|d| {
                d.with_timezone(&chrono::Local).format("%-d %b, %H:%M").to_string()
            }),
            kind: h.kind,
            step: h.step_idx.map(|i| i + 1),
            snippet: snippet(&h.text, &words),
            path: None,
        })
        .collect();
    out.extend(shared_hits);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snippet_is_the_text_around_the_match() {
        let text = format!("{} Supplier Portal remittance {}", "lorem ".repeat(40), "ipsum ".repeat(40));
        let s = snippet(&text, &["portal".into()]);
        assert!(s.starts_with('…') && s.ends_with('…'));
        assert!(s.starts_with("…lorem ") || s.starts_with("…Supplier"), "starts on a word: {s}");
        assert!(s.ends_with(" ipsum…") || s.ends_with("remittance…"), "ends on a word: {s}");
        assert!(s.contains("Supplier Portal remittance"));
        assert!(s.chars().count() < 2 * SNIPPET + 30);
        assert_eq!(snippet("Card 4111 1111 1111 1111 on file", &["card".into()]), "Card [redacted] on file");
    }
}
