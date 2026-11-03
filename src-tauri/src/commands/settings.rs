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

/// Names offered when adding an app exclusion, so the pattern is spelled the way capture sees it.
#[derive(Debug, Clone, Serialize)]
pub struct AppSuggestions {
    /// Apps open right now.
    pub running: Vec<String>,
    /// Apps seen in recordings, most recent first.
    pub recent: Vec<String>,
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
    /// "window" (the default: frames show the window being worked in) or "screen".
    pub screenshot_area: String,
    /// No downloads at all; Handoff then talks only to Ollama on this computer.
    pub offline: bool,
    pub desktop: handoff_capture::window::Desktop,
    pub data_dir: String,
    pub platform: &'static str,
    pub input: InputStatus,
    /// A folder the team shares (a synced drive): its exported guides show in the Library.
    pub shared_library: Option<String>,
    /// Make the video overview with every export.
    pub video_overview: bool,
    /// Its length: "short", "standard" or "full".
    pub video_length: String,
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
pub fn app_suggestions(state: State<AppState>) -> Result<AppSuggestions, String> {
    use handoff_capture::exclusions::is_ignored_app;
    let mut recent = state.store.lock().unwrap().recent_apps(20).map_err(err)?;
    recent.retain(|a| !is_ignored_app(a));
    let mut running = handoff_capture::window::running_apps();
    running.retain(|a| !is_ignored_app(a));
    Ok(AppSuggestions { running, recent })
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
        screenshot_area: store
            .setting("screenshot_area")
            .map_err(err)?
            .filter(|v| v == "screen")
            .unwrap_or_else(|| "window".into()),
        offline: handoff_analyze::net::offline(),
        desktop: handoff_capture::window::desktop(),
        data_dir: store.data_dir().display().to_string(),
        platform: std::env::consts::OS,
        input: input::status(),
        shared_library: store.setting("shared_library").map_err(err)?.filter(|p| !p.is_empty()),
        video_overview: store.setting("video_overview").map_err(err)?.as_deref() == Some("true"),
        video_length: store.setting("video_length").map_err(err)?.unwrap_or_else(|| "standard".into()),
    })
}

#[tauri::command]
pub fn set_setting(state: State<AppState>, key: String, value: String) -> Result<(), String> {
    const ALLOWED: &[&str] = &["capture_typed_text", "screenshot_area", "offline", "model", "transcriber", "shared_library", "video_overview", "video_length"];
    if !ALLOWED.contains(&key.as_str()) {
        return Err(format!("Unknown setting {key}."));
    }
    if key == "offline" {
        handoff_analyze::net::set_offline(value == "true");
    }
    state
        .store
        .lock()
        .unwrap()
        .set_setting(&key, &value)
        .map_err(err)
}

#[derive(Debug, Clone, Serialize)]
pub struct ScreenshotTest {
    pub ok: bool,
    pub ms: u64,
    pub width: u32,
    pub height: u32,
    pub error: Option<String>,
}

/// Take one screenshot and throw it away: whether screenshots work on this desktop, and how long
/// one takes (on Wayland they go through the desktop's portal or screencopy).
#[tauri::command]
pub async fn test_screenshot() -> ScreenshotTest {
    tauri::async_runtime::spawn_blocking(|| {
        let at = handoff_capture::window::active_window().map(|w| w.centre()).unwrap_or((0, 0));
        let t = std::time::Instant::now();
        match handoff_capture::screen::capture_monitor_at(at.0, at.1) {
            Ok(shot) => {
                let (width, height) = shot.image.dimensions();
                ScreenshotTest { ok: true, ms: t.elapsed().as_millis() as u64, width, height, error: None }
            }
            Err(e) => ScreenshotTest { ok: false, ms: t.elapsed().as_millis() as u64, width: 0, height: 0, error: Some(format!("{e:#}")) },
        }
    })
    .await
    .unwrap_or(ScreenshotTest { ok: false, ms: 0, width: 0, height: 0, error: Some("the test did not finish".into()) })
}

/// Read the mouse and keyboard for 20 seconds without recording, so Settings can show the hook
/// works. Settings calls it when it opens; the count stops when the time is up.
#[tauri::command]
pub fn check_input() {
    input::check_for(20);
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

/// The user's system accent colour as `#rrggbb`, so buttons match the native checkboxes and
/// focus rings. WKWebView draws native controls in the accent but offers it to CSS on no
/// platform version we can rely on.
#[tauri::command]
pub fn system_accent() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::{NSColor, NSColorSpace};
        let c = NSColor::controlAccentColor().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
        let to = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        Some(format!(
            "#{:02x}{:02x}{:02x}",
            to(c.redComponent()),
            to(c.greenComponent()),
            to(c.blueComponent())
        ))
    }
    #[cfg(not(target_os = "macos"))]
    None
}

/// Take one throwaway screenshot. On recent macOS the first capture through the window-list API
/// raises a second prompt ("bypass the system private window picker") even with Screen Recording
/// on; doing it from Settings puts that prompt in setup instead of in someone's first recording,
/// where its frames come out black.
#[tauri::command]
pub async fn prime_screen_capture() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| handoff_capture::screen::capture_monitor_at(0, 0).map(|_| ()))
        .await
        .map_err(err)?
        .map_err(err)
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
    let dir = app.state::<AppState>().data_dir.join("runs");
    let runs = std::fs::read_dir(&dir)
        .map(|r| r.flatten().filter(|e| e.path().is_dir()).count())
        .unwrap_or(0);
    Ok(StorageUsage {
        bytes: dir_size(&dir),
        runs,
        dir: dir.display().to_string(),
    })
}
