//! Follow along: a small window, always on top, walks the person through an exported guide step
//! by step, beside their work. It reads what any export writes (`playbook.json` and its images),
//! so it works on the successor's computer without the recordings.
//!
//! Optionally it moves on by itself: while following with that turned on, it reads clicks (the
//! name of the control clicked, never keys) and which window is in front, and turns the page when
//! the person starts one of the next steps. Nothing it sees is kept.

use super::err;
use handoff_capture::input::{self, InputEvent};
use handoff_export::follow::{read_guide, started, Guide, Signal};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};

struct Following {
    guide: Guide,
    page: usize,
    /// Stops the watcher (moving on by itself) when set.
    stop_watch: Option<Arc<AtomicBool>>,
}

static FOLLOWING: Mutex<Option<Following>> = Mutex::new(None);
/// The app the person works in, to hand the focus back to after they press Next or Back.
static WORK_APP: AtomicI32 = AtomicI32::new(0);
static TRACKING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize)]
pub struct FollowView {
    pub guide: Guide,
    pub page: usize,
    pub watching: bool,
}

/// Read a guide, a procedure or a handover pack from its folder (or its playbook.json), and let
/// the window show its pictures.
#[tauri::command]
pub fn open_guide(app: AppHandle, path: String) -> Result<Guide, String> {
    let guide = read_guide(std::path::Path::new(&path)).map_err(err)?;
    let _ = app.asset_protocol_scope().allow_directory(&guide.dir, true);
    Ok(guide)
}

fn build_window<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<tauri::WebviewWindow<R>> {
    let protect = std::env::var_os("HANDOFF_SHOW_IN_CAPTURE").is_none();
    let mut b = WebviewWindowBuilder::new(app, "follow", WebviewUrl::App("index.html?view=follow".into()))
        .title("Follow the guide")
        .inner_size(380.0, 620.0)
        .min_inner_size(320.0, 420.0)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        // Like every Handoff window, never in a recording.
        .content_protected(protect);
    // At the right edge of the screen, beside the work.
    if let Some(m) = app.primary_monitor().ok().flatten() {
        let s = m.scale_factor();
        let (w, h) = (m.size().width as f64 / s, m.size().height as f64 / s);
        b = b.position((w - 400.0).max(0.0), ((h - 620.0) / 2.0).max(40.0));
    }
    b.build()
}

/// Keep note of the app the person works in (not Handoff), while the follow window is open.
/// Only which app is in front; nothing else.
fn track_work_app<R: Runtime>(app: &AppHandle<R>) {
    if TRACKING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        while app.get_webview_window("follow").is_some() {
            if let Some(pid) = crate::tray::front_app() {
                WORK_APP.store(pid, Ordering::SeqCst);
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        TRACKING.store(false, Ordering::SeqCst);
    });
}

/// Open the guide at `path` in the follow window, from its first step.
#[tauri::command]
pub fn follow_guide(app: AppHandle, path: String) -> Result<(), String> {
    let guide = open_guide(app.clone(), path)?;
    if let Some(f) = FOLLOWING.lock().unwrap().take() {
        if let Some(stop) = f.stop_watch {
            stop.store(true, Ordering::SeqCst);
        }
    }
    tracing::info!(pages = guide.pages.len(), pack = guide.pack.len(), "following a guide");
    *FOLLOWING.lock().unwrap() = Some(Following { guide, page: 0, stop_watch: None });
    match app.get_webview_window("follow") {
        Some(w) => {
            let _ = w.emit("follow-load", ());
            let _ = w.show();
            let _ = w.set_focus();
        }
        None => {
            // Not on the command's thread: building a window there can wait on the main thread.
            let app2 = app.clone();
            std::thread::spawn(move || {
                if let Err(e) = build_window(&app2) {
                    tracing::warn!(error = %e, "follow window");
                }
            });
        }
    }
    track_work_app(&app);
    Ok(())
}

/// What the follow window shows.
#[tauri::command]
pub fn following() -> Option<FollowView> {
    FOLLOWING.lock().unwrap().as_ref().map(|f| FollowView {
        guide: f.guide.clone(),
        page: f.page,
        watching: f.stop_watch.is_some(),
    })
}

/// The person moved to another page (Next, Back, or a step picked from the list). The focus
/// goes to the app the step is done in when it is running, else back to the app they were
/// working in, so they can carry on there.
#[tauri::command]
pub fn follow_page(app: AppHandle, page: usize, hand_back: bool) {
    let step_app = {
        let mut guard = FOLLOWING.lock().unwrap();
        guard.as_mut().map(|f| {
            f.page = page.min(f.guide.pages.len().saturating_sub(1));
            f.guide.pages[f.page].choices.first().map(|c| c.app.clone()).unwrap_or_default()
        })
    };
    if !hand_back {
        return;
    }
    let pid = step_app
        .filter(|a| !a.is_empty())
        .and_then(|a| crate::tray::app_named(&a))
        .unwrap_or_else(|| WORK_APP.load(Ordering::SeqCst));
    if pid > 0 {
        crate::tray::activate_app(&app, pid);
    }
}

/// The pages from `from` on that the signal shows the person has started: the next one, or a
/// step or two further when they skipped a step that is only sometimes done.
fn next_started(guide: &Guide, from: usize, signal: &Signal) -> Option<usize> {
    (from + 1..guide.pages.len().min(from + 4))
        .find(|&i| guide.pages[i].choices.iter().any(|c| started(c, signal)))
        .filter(|&i| i == from + 1 || guide.pages[from + 1..i].iter().all(|p| p.kind != "core"))
}

/// Move on by itself, or stop doing so.
#[tauri::command]
pub fn follow_watch(app: AppHandle, on: bool) -> Result<(), String> {
    let mut guard = FOLLOWING.lock().unwrap();
    let f = guard.as_mut().ok_or("No guide is being followed.")?;
    if let Some(stop) = f.stop_watch.take() {
        stop.store(true, Ordering::SeqCst);
    }
    if !on {
        tracing::info!("following: stopped watching");
        return Ok(());
    }
    let stop = Arc::new(AtomicBool::new(false));
    f.stop_watch = Some(stop.clone());
    drop(guard);
    tracing::info!("following: moving on by itself");
    std::thread::spawn(move || {
        // Input is read for as long as this subscription lives; only clicks are looked at.
        let sub = input::subscribe();
        let mut last_window: Option<(String, String)> = None;
        // Until stopped, or the window is closed however it was.
        while !stop.load(Ordering::SeqCst) && app.get_webview_window("follow").is_some() {
            let mut signals = Vec::new();
            match sub.rx.recv_timeout(std::time::Duration::from_millis(300)) {
                Ok(InputEvent::Click { x, y, .. }) if x.is_finite() && y.is_finite() => {
                    if !handoff_capture::target::is_handoff_at(x, y) {
                        if let Some(t) = handoff_capture::target::target_at(x, y) {
                            signals.push(Signal::Click(t.label));
                        }
                    }
                }
                _ => {}
            }
            if let Some(w) = handoff_capture::window::active_window() {
                let now = (w.app.clone(), w.title.clone());
                if last_window.as_ref() != Some(&now) && !w.app.eq_ignore_ascii_case("handoff") {
                    signals.push(Signal::Window { app: w.app, title: w.title });
                }
                last_window = Some(now);
            }
            for signal in signals {
                let mut guard = FOLLOWING.lock().unwrap();
                let Some(f) = guard.as_mut() else { return };
                if let Some(to) = next_started(&f.guide, f.page, &signal) {
                    f.page = to;
                    drop(guard);
                    tracing::info!(page = to, "following: moved on by itself");
                    let _ = app.emit_to("follow", "follow-advance", to);
                    break;
                }
            }
        }
    });
    Ok(())
}

/// Record while following: an ordinary recording of the task, marked as a check of this guide.
#[tauri::command]
pub fn follow_record(app: AppHandle) -> Result<(), String> {
    let (dir, title) = {
        let guard = FOLLOWING.lock().unwrap();
        let f = guard.as_ref().ok_or("No guide is being followed.")?;
        (f.guide.dir.clone(), f.guide.title.clone())
    };
    let info = super::record::start_task(&app, &title)?;
    let state = app.state::<crate::state::AppState>();
    state.store.lock().unwrap().set_run_follow(info.run_id, &dir, &title).map_err(err)?;
    tracing::info!(run = info.run_id, "recording while following a guide");
    Ok(())
}

/// Stop the recording made while following and open its Review in the main window, as the menu
/// bar's "Stop and review" does: the guide's check is on its Export step.
#[tauri::command]
pub fn follow_stop(app: AppHandle) -> Result<(), String> {
    let summary = super::record::stop_current(&app)?.ok_or("Nothing is recording.")?;
    let _ = app.emit("recording-finished", &summary);
    crate::tray::show_main(&app);
    let _ = app.emit("open-review", summary.run_id);
    Ok(())
}

/// For a run made while following a guide: what the guide's author should look at.
#[derive(Debug, Clone, Serialize)]
pub struct GuideCheck {
    pub guide_title: String,
    pub guide_dir: String,
    pub findings: Vec<handoff_analyze::check::Finding>,
    /// The guide's folder is not there any more (followed from a drive since removed).
    pub guide_missing: bool,
}

fn check_of(store: &handoff_store::Store, run_id: i64) -> Result<Option<GuideCheck>, String> {
    use handoff_analyze::check::{compare, GuideStep};
    let Some((dir, title)) = store.run_follow(run_id).map_err(err)? else { return Ok(None) };
    let guide = match read_guide(std::path::Path::new(&dir)) {
        Ok(g) => g,
        Err(_) => return Ok(Some(GuideCheck { guide_title: title, guide_dir: dir, findings: Vec::new(), guide_missing: true })),
    };
    let run = store.run(run_id).map_err(err)?;
    let Some(steps) = super::procedure::run_steps(store, &run)? else {
        return Err("Write the guide for this recording first: the check compares its steps.".into());
    };
    let guide_steps: Vec<GuideStep> = guide
        .pages
        .iter()
        .flat_map(|p| {
            p.choices.iter().map(move |c| GuideStep {
                title: c.title.clone(),
                app: c.app.clone(),
                window_title: c.window_title.clone(),
                targets: c.targets.clone(),
                duration_ms: c.duration_ms,
                optional: p.kind != "core",
            })
        })
        .collect();
    Ok(Some(GuideCheck { guide_title: title, guide_dir: dir, findings: compare(&guide_steps, &steps), guide_missing: false }))
}

/// The check of the guide a run followed, if it followed one.
#[tauri::command]
pub fn guide_check(state: tauri::State<crate::state::AppState>, run_id: i64) -> Result<Option<GuideCheck>, String> {
    check_of(&state.store.lock().unwrap(), run_id)
}

/// Write the check as a report (Markdown and PDF) into `dest`, for the guide's author.
#[tauri::command]
pub fn save_guide_check(state: tauri::State<crate::state::AppState>, run_id: i64, dest: String) -> Result<String, String> {
    let store = state.store.lock().unwrap();
    let check = check_of(&store, run_id)?.ok_or("This recording did not follow a guide.")?;
    let run = store.run(run_id).map_err(err)?;
    let date = chrono::DateTime::from_timestamp_millis(run.started_at)
        .map(|d| d.with_timezone(&chrono::Local).format("%-d %b %Y").to_string())
        .unwrap_or_default();
    // In the brand of the guide that was followed, else the default preset.
    let followed = handoff_export::brand::Brand::read_from(std::path::Path::new(&check.guide_dir));
    let brand = if followed.is_default() { super::brand::resolve(&store, None) } else { followed };
    let pdf = handoff_export::follow::write_check_report(std::path::Path::new(&dest), &check.guide_title, &date, &check.findings, &brand).map_err(err)?;
    tracing::info!(run = run_id, findings = check.findings.len(), "guide check saved");
    Ok(pdf.display().to_string())
}

/// Stop following: the window closes and nothing more is read.
#[tauri::command]
pub fn follow_close(app: AppHandle) {
    if let Some(f) = FOLLOWING.lock().unwrap().take() {
        if let Some(stop) = f.stop_watch {
            stop.store(true, Ordering::SeqCst);
        }
    }
    if let Some(w) = app.get_webview_window("follow") {
        let _ = w.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use handoff_export::follow::{FollowStep, Page};

    fn page(kind: &str, target: &str) -> Page {
        Page {
            kind: kind.into(),
            condition: None,
            how_often: None,
            choices: vec![FollowStep {
                title: target.into(),
                detail: String::new(),
                app: "Safari".into(),
                window_title: String::new(),
                image: None,
                notes: Vec::new(),
                scrolls: Vec::new(),
                targets: vec![target.into()],
                duration_ms: None,
                clicks: Vec::new(),
                clip: None,
            }],
        }
    }

    #[test]
    fn moves_on_to_the_step_started_skipping_only_sometimes_steps() {
        let g = Guide {
            title: "t".into(),
            dir: String::new(),
            prerequisites: Vec::new(),
            pack: Vec::new(),
            brand: Default::default(),
            pages: vec![page("core", "Open"), page("conditional", "Ask Finance"), page("core", "Download"), page("core", "Save")],
        };
        let click = |l: &str| Signal::Click(l.into());
        assert_eq!(next_started(&g, 0, &click("Ask Finance")), Some(1));
        assert_eq!(next_started(&g, 0, &click("Download")), Some(2), "the second approval was not needed");
        assert_eq!(next_started(&g, 0, &click("Save")), None, "a core step is never skipped by itself");
        assert_eq!(next_started(&g, 3, &click("Open")), None, "never backwards");
    }
}
