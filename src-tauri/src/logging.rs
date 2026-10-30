//! The app's log: everything that goes to the terminal also goes to `handoff.log` in the platform
//! log folder, so a problem report can include it. Panics are written there with a backtrace,
//! and leave a marker so the next start can offer to send a report.
//!
//! What is logged is what the app did and what failed: run and step numbers, folders, errors.
//! Never screenshots, typed text, window titles or model-written step text.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{fmt, EnvFilter, Layer};

/// Matches `identifier` in tauri.conf.json; the log folder has to be known before Tauri starts.
const IDENTIFIER: &str = "org.likeclockwork.handoff";
const LOG_FILE: &str = "handoff.log";
const CRASH_MARKER: &str = "last-crash";
/// Rotate when the log reaches this size at startup; one previous file is kept.
const MAX_BYTES: u64 = 5 * 1024 * 1024;

static DIR: OnceLock<PathBuf> = OnceLock::new();

/// Where logs go: `$HANDOFF_DATA_DIR/logs` when a data folder override is set (tests keep their
/// own log), otherwise the folder Tauri's `app_log_dir` uses on each platform.
pub fn log_dir() -> PathBuf {
    DIR.get_or_init(|| {
        if let Some(d) = std::env::var_os(crate::storage::DATA_DIR_ENV).filter(|v| !v.is_empty()) {
            return PathBuf::from(d).join("logs");
        }
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        if cfg!(target_os = "macos") {
            home.join("Library/Logs").join(IDENTIFIER)
        } else if cfg!(target_os = "windows") {
            std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or(home)
                .join(IDENTIFIER)
                .join("logs")
        } else {
            std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".local/share"))
                .join(IDENTIFIER)
                .join("logs")
        }
    })
    .clone()
}

pub fn log_path() -> PathBuf {
    log_dir().join(LOG_FILE)
}

/// Start logging to the terminal and the log file, and record panics. `RUST_LOG` sets the
/// level (default info).
pub fn init() {
    let dir = log_dir();
    let file = std::fs::create_dir_all(&dir).ok().and_then(|_| {
        rotate(&dir.join(LOG_FILE), MAX_BYTES);
        OpenOptions::new().create(true).append(true).open(dir.join(LOG_FILE)).ok()
    });
    let filter = || EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let file_layer = file.map(|f| {
        fmt::layer()
            .with_ansi(false)
            .with_writer(Mutex::new(f))
            .with_filter(filter())
    });
    tracing_subscriber::registry()
        .with(fmt::layer().with_filter(filter()))
        .with(file_layer)
        .init();
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        os = std::env::consts::OS,
        arch = std::env::consts::ARCH,
        "Handoff starting"
    );

    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let backtrace = std::backtrace::Backtrace::force_capture();
        tracing::error!(panic = %info, %backtrace, "Handoff crashed");
        let _ = std::fs::write(log_dir().join(CRASH_MARKER), crate_time());
        previous(info);
    }));
}

fn crate_time() -> String {
    handoff_capture::now_ms().to_string()
}

/// Move a log over `max` bytes to `<name>.1`, replacing the previous one.
fn rotate(path: &Path, max: u64) {
    if std::fs::metadata(path).map(|m| m.len() > max).unwrap_or(false) {
        let _ = std::fs::rename(path, path.with_extension("log.1"));
    }
}

/// The last `lines` lines of the log (reads at most the last 256 KB).
pub fn tail(lines: usize) -> String {
    let Ok(mut f) = File::open(log_path()) else {
        return String::new();
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let start = len.saturating_sub(256 * 1024);
    let mut buf = String::new();
    if f.seek(SeekFrom::Start(start)).is_err() || f.read_to_string(&mut buf).is_err() {
        // Not UTF-8 in the middle of a character: read lossily instead.
        let mut bytes = Vec::new();
        let _ = f.seek(SeekFrom::Start(start)).and_then(|_| f.read_to_end(&mut bytes));
        buf = String::from_utf8_lossy(&bytes).into_owned();
    }
    let all: Vec<&str> = buf.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

/// Whether the previous session ended in a crash (and the report was not dealt with yet).
pub fn crashed_last_time() -> bool {
    log_dir().join(CRASH_MARKER).is_file()
}

pub fn clear_crash_marker() {
    let _ = std::fs::remove_file(log_dir().join(CRASH_MARKER));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_keeps_one_previous_file() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("handoff.log");
        std::fs::write(&log, vec![b'x'; 100]).unwrap();
        rotate(&log, 1000);
        assert!(log.is_file(), "small logs stay");
        rotate(&log, 10);
        assert!(!log.exists());
        assert_eq!(std::fs::read(dir.path().join("handoff.log.1")).unwrap().len(), 100);
    }
}
