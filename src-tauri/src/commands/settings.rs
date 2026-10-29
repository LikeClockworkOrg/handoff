use super::err;
use crate::state::AppState;
use handoff_capture::input::{self, InputStatus};
use handoff_store::{Exclusion, ExclusionKind, ExclusionMode};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

#[derive(Debug, Clone, Serialize)]
pub struct PermissionsStatus {
    pub platform: &'static str,
    pub screen_recording: bool,
    pub accessibility: bool,
    pub input_monitoring: bool,
    /// Input events observed since start; the real proof that the hooks work.
    pub events_seen: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StorageUsage {
    pub bytes: u64,
    pub runs: usize,
    pub dir: String,
}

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

#[tauri::command]
pub async fn permissions_status() -> PermissionsStatus {
    use tauri_plugin_macos_permissions as p;
    PermissionsStatus {
        platform: std::env::consts::OS,
        screen_recording: p::check_screen_recording_permission().await,
        accessibility: p::check_accessibility_permission().await,
        input_monitoring: p::check_input_monitoring_permission().await,
        events_seen: input::status().events_seen,
    }
}

/// Trigger the system prompt (or open the matching Privacy pane) for one permission.
#[tauri::command]
pub async fn request_permission(kind: String) -> Result<(), String> {
    use tauri_plugin_macos_permissions as p;
    match kind.as_str() {
        "screen_recording" => {
            p::request_screen_recording_permission().await;
            Ok(())
        }
        "accessibility" => {
            p::request_accessibility_permission().await;
            Ok(())
        }
        "input_monitoring" => p::request_input_monitoring_permission().await,
        _ => Err(format!("Unknown permission {kind}.")),
    }
}

fn dir_size(path: &std::path::Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => dir_size(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

#[tauri::command]
pub fn storage_usage(app: AppHandle) -> Result<StorageUsage, String> {
    let dir = app.path().app_data_dir().map_err(err)?.join("runs");
    let runs = std::fs::read_dir(&dir)
        .map(|r| r.flatten().filter(|e| e.path().is_dir()).count())
        .unwrap_or(0);
    Ok(StorageUsage {
        bytes: dir_size(&dir),
        runs,
        dir: dir.display().to_string(),
    })
}
