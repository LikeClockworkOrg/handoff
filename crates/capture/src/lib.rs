//! Capture layer: active window tracking, global input hooks, screenshots with duplicate
//! suppression, and the exclusion gate that pauses everything while a denied app is in front.
//!
//! A [`Session`] owns one recording run. It feeds frames, events and pauses to a
//! [`CaptureSink`] (the app wires that to the store) and reports status changes for the UI.

pub mod dedupe;
pub mod exclusions;
pub mod input;
pub mod screen;
pub mod session;
pub mod target;
pub mod window;

pub use exclusions::ExclusionSet;
pub use session::{CaptureSink, CaptureState, Session, SessionConfig, StatusEvent};

/// Milliseconds since the Unix epoch.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
