use handoff_capture::{CaptureSink, Session, StatusEvent};
use handoff_store::{NewEvent, NewFrame, Store};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};

pub struct CurrentRun {
    pub run_id: i64,
    pub task_id: i64,
    pub task_name: String,
}

pub struct AppState {
    pub store: Arc<Mutex<Store>>,
    pub session: Mutex<Option<Session>>,
    pub current: Mutex<Option<CurrentRun>>,
    /// Loaded OCR engine, kept between analyses because loading the models takes a moment.
    pub ocr: Mutex<Option<Arc<handoff_analyze::ocr::Ocr>>>,
}

impl AppState {
    pub fn new(store: Store) -> Self {
        AppState {
            store: Arc::new(Mutex::new(store)),
            session: Mutex::new(None),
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
    }
}
