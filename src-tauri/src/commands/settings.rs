use super::err;
use crate::state::AppState;
use handoff_capture::input::{self, InputStatus};
use handoff_store::{Exclusion, ExclusionKind, ExclusionMode};
use serde::Serialize;
use tauri::State;

#[derive(Debug, Clone, Serialize)]
pub struct Settings {
    pub capture_typed_text: bool,
    pub data_dir: String,
    pub platform: &'static str,
    pub input: InputStatus,
}

#[tauri::command]
pub fn list_exclusions(state: State<AppState>) -> Result<Vec<Exclusion>, String> {
    state.store.lock().unwrap().list_exclusions().map_err(err)
}

#[tauri::command]
pub fn add_exclusion(
    state: State<AppState>,
    kind: String,
    pattern: String,
) -> Result<Exclusion, String> {
    let kind = ExclusionKind::parse(&kind).ok_or("Unknown exclusion kind.")?;
    if pattern.trim().is_empty() {
        return Err("Type an app name or a title pattern.".into());
    }
    state
        .store
        .lock()
        .unwrap()
        .add_exclusion("global", kind, &pattern, ExclusionMode::Pause)
        .map_err(err)
}

#[tauri::command]
pub fn remove_exclusion(state: State<AppState>, id: i64) -> Result<(), String> {
    state.store.lock().unwrap().remove_exclusion(id).map_err(err)
}

#[tauri::command]
pub fn get_settings(state: State<AppState>) -> Result<Settings, String> {
    let store = state.store.lock().unwrap();
    Ok(Settings {
        capture_typed_text: store
            .setting("capture_typed_text")
            .map_err(err)?
            .as_deref()
            == Some("true"),
        data_dir: store.data_dir().display().to_string(),
        platform: std::env::consts::OS,
        input: input::status(),
    })
}

#[tauri::command]
pub fn set_setting(state: State<AppState>, key: String, value: String) -> Result<(), String> {
    const ALLOWED: &[&str] = &["capture_typed_text", "model"];
    if !ALLOWED.contains(&key.as_str()) {
        return Err(format!("Unknown setting {key}."));
    }
    state
        .store
        .lock()
        .unwrap()
        .set_setting(&key, &value)
        .map_err(err)
}
