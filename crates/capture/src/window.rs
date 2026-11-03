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

/// The owners of the windows the OS lists. On Windows and X11 that is every app with a window.
#[cfg(not(target_os = "macos"))]
fn window_owners() -> Vec<String> {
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

#[cfg(target_os = "windows")]
fn app_names() -> Vec<String> {
    window_owners()
}

/// On Linux the window list misses native Wayland apps (only X11 and XWayland windows are
/// listed), so add the installed apps that are running: each `.desktop` entry whose program is
/// a running process, named by its window class, which is what window tracking reports.
#[cfg(target_os = "linux")]
fn app_names() -> Vec<String> {
    let mut names = window_owners();
    names.extend(linux::running_apps(&linux::desktop_dirs(), &linux::running_programs()));
    names
}

#[cfg(any(target_os = "linux", test))]
mod linux {
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};

    /// An installed app: the window class its windows carry, and the program names it runs as.
    #[derive(Debug, PartialEq)]
    pub struct App {
        pub class: String,
        pub programs: Vec<String>,
    }

    fn base(path: &str) -> String {
        path.rsplit('/').next().unwrap_or(path).to_string()
    }

    /// Read one `.desktop` file: applications only, not hidden ones.
    pub fn parse_entry(text: &str) -> Option<App> {
        let mut in_entry = false;
        let (mut kind, mut exec, mut wm_class, mut hidden) = (None, None, None, false);
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                in_entry = line == "[Desktop Entry]";
                continue;
            }
            if !in_entry {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            match k.trim() {
                "Type" => kind = Some(v.trim().to_string()),
                "Exec" => exec = Some(v.trim().to_string()),
                "StartupWMClass" => wm_class = Some(v.trim().to_string()),
                "NoDisplay" | "Hidden" => hidden |= v.trim() == "true",
                _ => {}
            }
        }
        if kind.as_deref() != Some("Application") || hidden {
            return None;
        }
        // The program: the first word that is not `env` or a VAR=value, unquoted.
        let program = exec.as_deref().and_then(|e| {
            e.split_whitespace()
                .map(|w| w.trim_matches('"'))
                .find(|w| *w != "env" && !w.contains('='))
                .map(base)
        });
        let class = wm_class.clone().or_else(|| program.clone())?;
        let mut programs: Vec<String> = [program, Some(class.clone())]
            .into_iter()
            .flatten()
            .map(|p| p.to_lowercase())
            .filter(|p| !p.is_empty() && p != "flatpak" && p != "sh" && p != "bash")
            .collect();
        programs.dedup();
        Some(App { class, programs })
    }

    /// Where `.desktop` files live: the user's, the system's, Flatpak's and Snap's.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn desktop_dirs() -> Vec<PathBuf> {
        let home = std::env::var("HOME").unwrap_or_default();
        let data_home = std::env::var("XDG_DATA_HOME").unwrap_or_else(|_| format!("{home}/.local/share"));
        let data_dirs = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
        let mut dirs: Vec<PathBuf> = std::iter::once(data_home)
            .chain(data_dirs.split(':').map(str::to_string))
            .chain([
                "/var/lib/flatpak/exports/share".to_string(),
                format!("{home}/.local/share/flatpak/exports/share"),
                "/var/lib/snapd/desktop".to_string(),
            ])
            .map(|d| Path::new(&d).join("applications"))
            .collect();
        dirs.dedup();
        dirs
    }

    /// Names the user's processes run as: the executable, its short name and the first
    /// arguments (Electron apps such as Obsidian run as `electron …/obsidian/app.asar`).
    #[cfg(unix)]
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn running_programs() -> HashSet<String> {
        use std::os::unix::fs::MetadataExt;
        let uid = std::fs::metadata("/proc/self").map(|m| m.uid()).unwrap_or(0);
        let mut out = HashSet::new();
        let Ok(entries) = std::fs::read_dir("/proc") else { return out };
        for e in entries.flatten() {
            let dir = e.path();
            if !dir.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.chars().all(|c| c.is_ascii_digit())) {
                continue;
            }
            if std::fs::metadata(&dir).map(|m| m.uid()).ok() != Some(uid) {
                continue;
            }
            if let Ok(exe) = std::fs::read_link(dir.join("exe")) {
                out.insert(base(&exe.to_string_lossy()).to_lowercase());
            }
            if let Ok(comm) = std::fs::read_to_string(dir.join("comm")) {
                out.insert(comm.trim().to_lowercase());
            }
            if let Ok(cmd) = std::fs::read(dir.join("cmdline")) {
                for arg in cmd.split(|b| *b == 0).take(3).filter(|a| !a.is_empty()) {
                    let arg = String::from_utf8_lossy(arg).to_lowercase();
                    for part in arg.split('/').filter(|p| !p.is_empty()) {
                        out.insert(part.to_string());
                    }
                }
            }
        }
        out
    }

    /// Installed apps with a program among `running`, by window class.
    pub fn running_apps(dirs: &[PathBuf], running: &HashSet<String>) -> Vec<String> {
        let mut out = Vec::new();
        for dir in dirs {
            let Ok(entries) = std::fs::read_dir(dir) else { continue };
            for e in entries.flatten() {
                let path = e.path();
                if path.extension().is_none_or(|x| x != "desktop") {
                    continue;
                }
                let Some(app) = std::fs::read_to_string(&path).ok().and_then(|t| parse_entry(&t)) else { continue };
                if app.programs.iter().any(|p| running.contains(p)) && !app.class.eq_ignore_ascii_case("handoff") {
                    out.push(app.class);
                }
            }
        }
        out
    }
}

/// What this desktop lets Handoff see.
#[derive(Debug, Clone, Serialize)]
pub struct Desktop {
    /// A Linux Wayland session: no global input, and window tracking only where the compositor
    /// offers it (KDE Plasma, Hyprland).
    pub wayland: bool,
    /// Whether the window in front can be named. Without it, exclusions cannot pause recording.
    pub window_tracking: bool,
    /// `XDG_CURRENT_DESKTOP` on Linux, for messages and problem reports.
    pub name: String,
    /// Whether a focused password field can be recognised. Where it cannot, typed text is
    /// never kept.
    pub password_fields: bool,
}

pub fn desktop() -> Desktop {
    let var = |k: &str| std::env::var(k).unwrap_or_default();
    let wayland = cfg!(target_os = "linux")
        && (var("XDG_SESSION_TYPE").eq_ignore_ascii_case("wayland") || !var("WAYLAND_DISPLAY").is_empty());
    Desktop {
        wayland,
        // macOS and Windows always name the window in front. Probing here asks about whatever is
        // in front when Settings opens, which is Handoff itself, and on a Mac that probe came
        // back empty, so Settings said exclusions could not work there. Only a Linux desktop
        // may really not say.
        window_tracking: !cfg!(target_os = "linux") || active_window().is_some_and(|w| !w.app.is_empty()),
        name: var("XDG_CURRENT_DESKTOP"),
        password_fields: crate::target::password_fields_recognised(),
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

#[cfg(test)]
mod linux_tests {
    use super::linux::{parse_entry, running_apps, App};
    use std::collections::HashSet;

    #[test]
    fn desktop_entries_name_apps_by_window_class() {
        let warp = "[Desktop Entry]\nType=Application\nName=Warp\nExec=warp-terminal %U\nStartupWMClass=dev.warp.Warp\n";
        assert_eq!(
            parse_entry(warp),
            Some(App { class: "dev.warp.Warp".into(), programs: vec!["warp-terminal".into(), "dev.warp.warp".into()] })
        );
        let firefox = "[Desktop Entry]\nType=Application\nExec=env MOZ_ENABLE_WAYLAND=1 /usr/lib/firefox/firefox %u\n[Desktop Action new]\nExec=firefox --new-window\n";
        assert_eq!(parse_entry(firefox).unwrap().class, "firefox");
        assert!(parse_entry("[Desktop Entry]\nType=Application\nExec=x\nNoDisplay=true\n").is_none());
        assert!(parse_entry("[Desktop Entry]\nType=Link\nURL=https://example.com\n").is_none());
    }

    #[test]
    fn running_apps_come_from_installed_entries_whose_program_runs() {
        let dir = std::env::temp_dir().join(format!("handoff-desktop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let entries = [
            ("obsidian.desktop", "[Desktop Entry]\nType=Application\nExec=/usr/bin/obsidian %U\nStartupWMClass=obsidian\n"),
            ("teams.desktop", "[Desktop Entry]\nType=Application\nExec=teams-for-linux %U\nStartupWMClass=teams-for-linux\n"),
            ("spotify.desktop", "[Desktop Entry]\nType=Application\nExec=spotify %U\nStartupWMClass=spotify\n"),
            ("gimp.desktop", "[Desktop Entry]\nType=Application\nExec=gimp-2.10 %U\n"),
            ("handoff.desktop", "[Desktop Entry]\nType=Application\nExec=handoff\nStartupWMClass=handoff\n"),
        ];
        for (name, text) in entries {
            std::fs::write(dir.join(name), text).unwrap();
        }
        // As /proc reports them: Obsidian runs as electron with its app path in the arguments.
        let running: HashSet<String> =
            ["electron", "usr", "lib", "obsidian", "app.asar", "teams-for-linux", "spotify", "handoff"]
                .into_iter()
                .map(String::from)
                .collect();
        let mut apps = running_apps(&[dir.clone()], &running);
        apps.sort();
        assert_eq!(apps, ["obsidian", "spotify", "teams-for-linux"]);
        std::fs::remove_dir_all(dir).unwrap();
    }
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
