use handoff_capture::{CaptureSink, Session, StatusEvent};
use handoff_store::{NewEvent, NewFrame, Store};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};

pub struct CurrentRun {
    pub run_id: i64,
    pub task_id: i64,
    pub task_name: String,
}

pub struct AppState {
    pub store: Arc<Mutex<Store>>,
    /// Folder holding the database, frames and OCR models (see `storage`).
    pub data_dir: PathBuf,
    /// The platform app-data folder, which keeps the storage pointer file.
    pub default_dir: PathBuf,
    /// The chosen data folder when it is not reachable; recording is refused meanwhile.
    pub storage_unavailable: Option<PathBuf>,
    /// The data folder comes from `HANDOFF_DATA_DIR`.
    pub env_override: bool,
    pub session: Mutex<Option<Session>>,
    pub current: Mutex<Option<CurrentRun>>,
    /// A voice note being recorded.
    pub voice: Mutex<Option<crate::voice::Recorder>>,
    /// Loaded OCR engine, kept between analyses because loading the models takes a moment.
    pub ocr: Mutex<Option<Arc<handoff_analyze::ocr::Ocr>>>,
}

impl AppState {
    pub fn new(store: Store, default_dir: PathBuf, resolved: crate::storage::Resolved) -> Self {
        AppState {
            store: Arc::new(Mutex::new(store)),
            data_dir: resolved.dir,
            default_dir,
            storage_unavailable: resolved.unavailable,
            env_override: resolved.env_override,
            session: Mutex::new(None),
            voice: Mutex::new(None),
            current: Mutex::new(None),
            ocr: Mutex::new(None),
        }
    }
}

/// Writes capture output to the store and forwards status to the window as `capture-status`.
pub struct StoreSink {
    pub store: Arc<Mutex<Store>>,
    pub app: AppHandle,
}

impl CaptureSink for StoreSink {
    fn frame(&self, frame: NewFrame) -> anyhow::Result<i64> {
        Ok(self.store.lock().unwrap().insert_frame(&frame)?)
    }

    fn event(&self, event: NewEvent) -> anyhow::Result<i64> {
        Ok(self.store.lock().unwrap().insert_event(&event)?)
    }

    fn pause_started(&self, run_id: i64, ts: i64, reason: &str) -> anyhow::Result<i64> {
        Ok(self.store.lock().unwrap().start_pause(run_id, ts, reason)?)
    }

    fn pause_ended(&self, pause_id: i64, ts: i64) -> anyhow::Result<()> {
        Ok(self.store.lock().unwrap().end_pause(pause_id, ts)?)
    }

    fn status(&self, status: &StatusEvent) {
        if let Err(e) = self.app.emit("capture-status", status) {
            tracing::warn!(error = %e, "emit capture-status");
        }
        crate::tray::on_status(&self.app, status);
    }
}
