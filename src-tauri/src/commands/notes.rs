//! Notes: context the person adds, typed or transcribed from speech, about a moment during the
//! recording or about the span of one or more steps afterwards.

use super::err;
use crate::state::AppState;
use handoff_capture::now_ms;
use handoff_store::Note;
use tauri::{AppHandle, Emitter, State};

fn check_text(text: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err("The note is empty.".into());
    }
    Ok(())
}

fn check_source(source: &str) -> Result<(), String> {
    match source {
        "typed" | "voice" => Ok(()),
        _ => Err(format!("Unknown note source {source}.")),
    }
}

/// A note about this moment of the recording in progress.
#[tauri::command]
pub fn add_note_now(app: AppHandle, state: State<AppState>, text: String, source: String) -> Result<Note, String> {
    check_text(&text)?;
    check_source(&source)?;
    let run_id = state
        .current
        .lock()
        .unwrap()
        .as_ref()
        .map(|c| c.run_id)
        .ok_or("Nothing is recording.")?;
    let now = now_ms();
    let note = state.store.lock().unwrap().add_note(run_id, now, now, now, &text, &source).map_err(err)?;
    // The Record screen counts notes, including ones added from the menu bar's note window.
    let _ = app.emit("note-added", &note);
    Ok(note)
}

/// A note about a span of a finished recording, usually the steps someone selected.
#[tauri::command]
pub fn add_note(
    state: State<AppState>,
    run_id: i64,
    start_ts: i64,
    end_ts: i64,
    text: String,
    source: String,
) -> Result<Vec<Note>, String> {
    check_text(&text)?;
    check_source(&source)?;
    let store = state.store.lock().unwrap();
    store.add_note(run_id, now_ms(), start_ts, end_ts, &text, &source).map_err(err)?;
    store.notes(run_id).map_err(err)
}

#[tauri::command]
pub fn list_notes(state: State<AppState>, run_id: i64) -> Result<Vec<Note>, String> {
    state.store.lock().unwrap().notes(run_id).map_err(err)
}

#[tauri::command]
pub fn update_note(state: State<AppState>, run_id: i64, note_id: i64, text: String) -> Result<Vec<Note>, String> {
    check_text(&text)?;
    let store = state.store.lock().unwrap();
    store.update_note(note_id, &text).map_err(err)?;
    store.notes(run_id).map_err(err)
}

#[tauri::command]
pub fn delete_note(state: State<AppState>, run_id: i64, note_id: i64) -> Result<Vec<Note>, String> {
    let store = state.store.lock().unwrap();
    store.delete_note(note_id).map_err(err)?;
    store.notes(run_id).map_err(err)
}
