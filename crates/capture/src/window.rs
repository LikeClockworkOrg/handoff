//! Active window detection.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct ActiveWindow {
    /// Application name (`Mail`, `Safari`, `OUTLOOK.EXE` on Windows, process name on Linux).
    pub app: String,
    pub title: String,
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl ActiveWindow {
    /// Centre point, used to pick the monitor to capture.
    pub fn centre(&self) -> (i32, i32) {
        (
            self.x + (self.w / 2) as i32,
            self.y + (self.h / 2) as i32,
        )
    }

    pub fn same_window(&self, other: &ActiveWindow) -> bool {
        self.app == other.app && self.title == other.title
    }
}

/// Query the OS for the focused window. `None` when the platform cannot tell (for example a
/// Wayland session without the needed protocol, or macOS without Screen Recording permission
/// for the title).
pub fn active_window() -> Option<ActiveWindow> {
    let w = active_win_pos_rs::get_active_window().ok()?;
    let app = if w.app_name.is_empty() {
        w.process_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default()
    } else {
        w.app_name
    };
    Some(ActiveWindow {
        app,
        title: w.title,
        x: w.position.x as i32,
        y: w.position.y as i32,
        w: w.position.width.max(0.0) as u32,
        h: w.position.height.max(0.0) as u32,
    })
}
