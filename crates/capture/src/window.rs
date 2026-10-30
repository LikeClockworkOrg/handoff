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

/// Names of the apps open right now, sorted and without duplicates, spelled exactly as
/// [`active_window`] reports them so an exclusion picked from this list matches. Handoff itself
/// is left out.
pub fn running_apps() -> Vec<String> {
    let mut names: Vec<String> = app_names()
        .into_iter()
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    names
}

/// On macOS, the running apps that show in the Dock. Their names equal the window owner names
/// `active_window` returns, and unlike the on-screen window list they include minimised apps,
/// apps on other Spaces and apps with no window open, while leaving out agents such as the
/// Dock or Window Server.
#[cfg(target_os = "macos")]
fn app_names() -> Vec<String> {
    use objc2_app_kit::{NSApplicationActivationPolicy, NSWorkspace};
    let own = std::process::id() as i32;
    NSWorkspace::sharedWorkspace()
        .runningApplications()
        .iter()
        .filter(|a| {
            a.activationPolicy() == NSApplicationActivationPolicy::Regular
                && a.processIdentifier() != own
        })
        .filter_map(|a| a.localizedName().map(|n| n.to_string()))
        .collect()
}

/// Elsewhere, the owners of the windows the OS lists.
#[cfg(not(target_os = "macos"))]
fn app_names() -> Vec<String> {
    let own = std::process::id();
    xcap::Window::all()
        .map(|ws| {
            ws.iter()
                .filter(|w| w.pid().map(|p| p != own).unwrap_or(true))
                .filter_map(|w| w.app_name().ok())
                .collect()
        })
        .unwrap_or_default()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_apps_are_sorted_unique_and_exclude_self() {
        let apps = running_apps();
        let mut sorted = apps.clone();
        sorted.sort_by_key(|n| n.to_lowercase());
        assert_eq!(apps, sorted);
        assert!(apps.iter().all(|a| !a.trim().is_empty()));
        for pair in apps.windows(2) {
            assert!(!pair[0].eq_ignore_ascii_case(&pair[1]));
        }
    }
}
