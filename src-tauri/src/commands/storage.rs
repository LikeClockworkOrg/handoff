use super::err;
use crate::state::AppState;
use crate::storage::{self, Pointer, Volume};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, State};

#[derive(Debug, Clone, Serialize)]
pub struct StorageLocation {
    /// Folder in use now.
    pub dir: String,
    pub default_dir: String,
    pub is_default: bool,
    /// Free and total bytes on the drive holding `dir`.
    pub free_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    /// The chosen folder when it is not reachable (recording is refused until it is): missing
    /// at startup, or disconnected since.
    pub unavailable: Option<String>,
    /// Set by `HANDOFF_DATA_DIR`, so it cannot be changed here.
    pub env_override: bool,
    /// External drives to offer.
    pub volumes: Vec<Volume>,
}

#[tauri::command]
pub fn storage_location(state: State<AppState>) -> StorageLocation {
    let space = storage::space(&state.data_dir);
    StorageLocation {
        dir: state.data_dir.display().to_string(),
        default_dir: state.default_dir.display().to_string(),
        is_default: state.data_dir == state.default_dir,
        free_bytes: space.map(|s| s.0),
        total_bytes: space.map(|s| s.1),
        unavailable: state
            .storage_unavailable
            .clone()
            .or_else(|| (!state.data_dir.is_dir()).then(|| state.data_dir.clone()))
            .map(|p| p.display().to_string()),
        env_override: state.env_override,
        volumes: storage::volumes(),
    }
}

/// Copy all recordings to `dest` and make it the data folder from the next start. Returns the
/// folder the data went to. The UI then calls `restart_app`; the old copy is deleted once the
/// new folder has opened.
#[tauri::command]
pub fn move_storage(state: State<AppState>, dest: String) -> Result<String, String> {
    if state.env_override {
        return Err(format!(
            "This session's data folder is set by {}. Start Handoff without it to change the location here.",
            storage::DATA_DIR_ENV
        ));
    }
    if state.session.lock().unwrap().is_some() {
        return Err("Stop the recording first, then change where recordings are kept.".into());
    }
    let dest = PathBuf::from(dest.trim());
    let target = if dest == state.default_dir {
        dest
    } else {
        storage::target_for(&dest)
    };
    if target == state.data_dir {
        return Err("Recordings are already kept there.".into());
    }
    if target.starts_with(&state.data_dir) || state.data_dir.starts_with(&target) {
        return Err("Choose a folder outside the current data folder.".into());
    }
    std::fs::create_dir_all(&target)
        .map_err(|e| format!("Handoff cannot write to {}: {e}", target.display()))?;
    check_empty(&target)?;

    let store = state.store.lock().unwrap();
    let runs = store.run_count().map_err(err)?;
    tracing::info!(from = %state.data_dir.display(), to = %target.display(), runs, "moving data");
    store
        .copy_database_to(&target)
        .map_err(|e| format!("Copying the database to {} failed: {e}", target.display()))?;
    let copied = storage::copy_files(&state.data_dir, &target)
        .map_err(|e| format!("Copying recordings to {} failed: {e}", target.display()))?;

    // Check the copy before pointing at it.
    let copy = handoff_store::Store::open(&target).map_err(err)?;
    let copy_runs = copy.run_count().map_err(err)?;
    let expected = storage::count_files(&state.data_dir);
    if copy_runs != runs || copied != expected {
        let _ = storage::remove_data(&target);
        return Err(format!(
            "The copy in {} is incomplete ({copy_runs} of {runs} recordings, {copied} of {expected} files), so nothing was changed.",
            target.display()
        ));
    }
    drop(copy);

    let pointer = Pointer {
        data_dir: (target != state.default_dir).then(|| target.clone()),
        cleanup: Some(state.data_dir.clone()),
        volume: storage::volume_ref(&target),
    };
    storage::write_pointer(&state.default_dir, &pointer).map_err(err)?;
    tracing::info!(to = %target.display(), files = copied, "data copied; restart to switch");
    Ok(target.display().to_string())
}

/// Refuse a folder that already holds someone's recordings; an empty Handoff database there
/// (for example one created while its drive was missing) is cleared.
fn check_empty(target: &Path) -> Result<(), String> {
    if !target.join("handoff.db").exists() {
        return Ok(());
    }
    let runs = handoff_store::Store::open(target)
        .and_then(|s| s.run_count())
        .map_err(err)?;
    if runs > 0 {
        return Err(format!(
            "{} already holds {runs} Handoff recording{}. Choose an empty folder.",
            target.display(),
            if runs == 1 { "" } else { "s" }
        ));
    }
    storage::remove_data(target).map_err(err)
}

#[tauri::command]
pub fn restart_app(app: AppHandle) {
    app.restart();
}
