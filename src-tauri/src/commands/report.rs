//! Problem reports: what is sent is shown in full first, then the user's own mail app opens with
//! the message addressed and filled in. Handoff itself never sends anything over the network.

use super::err;
use crate::logging;
use crate::state::AppState;
use handoff_analyze::llm::ollama::DEFAULT_BASE;
use handoff_analyze::llm::{pick_model, Ollama};
use serde::Serialize;
use tauri::State;

/// Where problem reports go.
pub const SUPPORT_EMAIL: &str = "james@likeclockwork.org";

/// Log lines included in a report.
const LOG_LINES: usize = 200;
/// Longest message body put into the mail link; the full report is also saved as a file.
const MAX_BODY_CHARS: usize = 20_000;

#[derive(Debug, Clone, Serialize)]
pub struct ReportInfo {
    pub support_email: &'static str,
    /// System details, one "Label: value" per line, exactly as they will be sent.
    pub details: String,
    pub log_tail: String,
    pub log_path: String,
    /// The last session ended in a crash and no report was sent or dismissed since.
    pub crashed_last_time: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SentReport {
    pub report_path: String,
    pub email: &'static str,
}

fn command_output(cmd: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(cmd).args(args).output().ok()?;
    let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (!s.is_empty()).then_some(s)
}

fn os_version() -> String {
    if cfg!(target_os = "macos") {
        match (
            command_output("/usr/bin/sw_vers", &["-productVersion"]),
            command_output("/usr/bin/sw_vers", &["-buildVersion"]),
        ) {
            (Some(v), Some(b)) => format!("macOS {v} ({b})"),
            (Some(v), None) => format!("macOS {v}"),
            _ => "macOS".into(),
        }
    } else {
        std::env::consts::OS.into()
    }
}

fn chip() -> String {
    if cfg!(target_os = "macos") {
        command_output("/usr/sbin/sysctl", &["-n", "machdep.cpu.brand_string"])
            .unwrap_or_else(|| std::env::consts::ARCH.into())
    } else {
        std::env::consts::ARCH.into()
    }
}

#[tauri::command]
pub async fn problem_report_info(state: State<'_, AppState>) -> Result<ReportInfo, String> {
    use tauri_plugin_macos_permissions as p;
    let preferred = state.store.lock().unwrap().setting("model").map_err(err)?;
    let model = match Ollama::new(DEFAULT_BASE).models().await {
        Ok(models) => pick_model(&models, preferred.as_deref()).unwrap_or_else(|| "none installed".into()),
        Err(_) => "Ollama not running".into(),
    };
    let input = handoff_capture::input::status();
    let mut details = vec![
        format!("Handoff: {}", env!("CARGO_PKG_VERSION")),
        format!("System: {}", os_version()),
        format!("Chip: {} ({})", chip(), std::env::consts::ARCH),
        format!("Local model: {model}"),
        format!(
            "Input hook ({}): {}",
            input.method,
            match &input.error {
                Some(e) => format!("error: {e}"),
                None => format!("{} events seen", input.events_seen),
            }
        ),
    ];
    if cfg!(target_os = "linux") {
        let d = handoff_capture::window::desktop();
        details.push(format!(
            "Desktop: {} ({}), window tracking {}",
            if d.name.is_empty() { "unknown" } else { &d.name },
            if d.wayland { "Wayland" } else { "X11" },
            if d.window_tracking { "yes" } else { "no" },
        ));
    }
    if cfg!(target_os = "macos") {
        let yes = |b: bool| if b { "on" } else { "off" };
        details.push(format!(
            "Permissions: Screen Recording {}, Accessibility {}, Input Monitoring {}",
            yes(p::check_screen_recording_permission().await),
            yes(p::check_accessibility_permission().await),
            yes(p::check_input_monitoring_permission().await),
        ));
    }
    details.push(format!(
        "Storage: {}",
        if state.storage_unavailable.is_some() || !state.data_dir.is_dir() {
            "not reachable"
        } else if state.data_dir == state.default_dir {
            "this computer"
        } else {
            "custom folder"
        }
    ));
    Ok(ReportInfo {
        support_email: SUPPORT_EMAIL,
        details: details.join("\n"),
        log_tail: logging::tail(LOG_LINES),
        log_path: logging::log_path().display().to_string(),
        crashed_last_time: logging::crashed_last_time(),
    })
}

/// Errors from the window (uncaught exceptions, failed promises) go into the same log.
#[tauri::command]
pub fn log_ui_error(message: String) {
    let message: String = message.chars().take(2000).collect();
    tracing::error!(target: "ui", %message, "error in the window");
}

#[tauri::command]
pub fn dismiss_crash_notice() {
    logging::clear_crash_marker();
}

/// Save the report next to the log and open the mail app with it addressed to support.
#[tauri::command]
pub fn send_problem_report(
    description: String,
    details: String,
    include_log: bool,
) -> Result<SentReport, String> {
    let report = report_text(&description, &details, include_log.then(|| logging::tail(LOG_LINES)).as_deref());
    let path = logging::log_dir().join(format!("report-{}.txt", handoff_capture::now_ms()));
    std::fs::write(&path, &report).map_err(err)?;

    let subject = format!("Handoff problem report ({})", env!("CARGO_PKG_VERSION"));
    let mut body: String = report.chars().take(MAX_BODY_CHARS).collect();
    if body.len() < report.len() {
        body.push_str("\n[…] The full report is attached or saved on the sender's computer.\n");
    }
    body.push_str(&format!("\nReport file: {}\n", path.display()));
    let url = mailto(SUPPORT_EMAIL, &subject, &body);
    tauri_plugin_opener::open_url(url, None::<&str>).map_err(|e| {
        format!(
            "Could not open your email app ({e}). The report is saved at {}; email it to {SUPPORT_EMAIL}.",
            path.display()
        )
    })?;
    logging::clear_crash_marker();
    tracing::info!(include_log, "problem report opened in the mail app");
    Ok(SentReport {
        report_path: path.display().to_string(),
        email: SUPPORT_EMAIL,
    })
}

fn report_text(description: &str, details: &str, log: Option<&str>) -> String {
    let what = description.trim();
    let mut out = format!(
        "What happened\n-------------\n{}\n\nSystem\n------\n{}\n",
        if what.is_empty() { "(not described)" } else { what },
        details.trim()
    );
    match log {
        Some(l) if !l.trim().is_empty() => {
            out.push_str(&format!("\nRecent log\n----------\n{}\n", l.trim_end()))
        }
        Some(_) => out.push_str("\nRecent log\n----------\n(empty)\n"),
        None => out.push_str("\n(The log was not included.)\n"),
    }
    out
}

/// A `mailto:` link with the subject and body percent-encoded (RFC 6068).
fn mailto(to: &str, subject: &str, body: &str) -> String {
    fn enc(s: &str) -> String {
        s.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
                _ => format!("%{b:02X}"),
            })
            .collect()
    }
    format!("mailto:{to}?subject={}&body={}", enc(subject), enc(body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mailto_encodes_everything_but_unreserved() {
        let u = mailto("a@b.org", "Problem (0.1)", "Line 1\nA&B=C? 100%");
        assert_eq!(
            u,
            "mailto:a@b.org?subject=Problem%20%280.1%29&body=Line%201%0AA%26B%3DC%3F%20100%25"
        );
    }

    #[test]
    fn report_has_sections_and_respects_the_log_choice() {
        let r = report_text("  It froze  ", "Handoff: 0.1.0", Some("line a\nline b"));
        assert!(r.starts_with("What happened\n-------------\nIt froze\n"));
        assert!(r.contains("System\n------\nHandoff: 0.1.0"));
        assert!(r.contains("Recent log\n----------\nline a\nline b"));
        let r = report_text("", "x", None);
        assert!(r.contains("(not described)"));
        assert!(r.contains("The log was not included"));
    }

    #[test]
    fn reports_go_to_support() {
        assert_eq!(SUPPORT_EMAIL, "james@likeclockwork.org");
    }
}
