//! One recording session: merges input, window and heartbeat signals, applies the exclusion
//! gate, takes screenshots and hands everything to a [`CaptureSink`].

use crate::dedupe::{hash_string, Deduper};
use crate::exclusions::ExclusionSet;
use crate::input::{self, InputEvent};
use crate::screen::{self, Rect};
use crate::window::{active_window, ActiveWindow};
use crossbeam_channel::{bounded, select, tick, unbounded, Receiver, Sender};
use handoff_store::{FrameTrigger, NewEvent, NewFrame};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Where frames, events and pauses go. Implemented by the app over the store.
pub trait CaptureSink: Send + 'static {
    fn frame(&self, frame: NewFrame) -> anyhow::Result<i64>;
    fn event(&self, event: NewEvent) -> anyhow::Result<i64>;
    fn pause_started(&self, run_id: i64, ts: i64, reason: &str) -> anyhow::Result<i64>;
    fn pause_ended(&self, pause_id: i64, ts: i64) -> anyhow::Result<()>;
    /// Status changes for the UI. Default does nothing.
    fn status(&self, _status: &StatusEvent) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureState {
    Recording,
    PausedByUser,
    PausedByExclusion,
    Stopped,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatusEvent {
    pub run_id: i64,
    pub state: CaptureState,
    pub app: String,
    pub title: String,
    pub frames: u64,
    pub events: u64,
    /// Label of the exclusion rule currently pausing capture.
    pub excluded_by: Option<String>,
    pub elapsed_active_ms: i64,
    pub started_at: i64,
    /// Set when the platform cannot report the active window (titles and apps stay empty).
    pub window_tracking: bool,
}

#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub run_id: i64,
    pub run_dir: PathBuf,
    pub exclusions: ExclusionSet,
    pub heartbeat: Duration,
    pub click_delay: Duration,
    pub click_debounce: Duration,
    pub window_poll: Duration,
    /// How long a window that has just come to the front is given to name itself before its
    /// first screenshot: a new browser tab shows its page while still called "Untitled", so a
    /// title exclusion could not match it yet.
    pub window_settle: Duration,
    pub dedupe_threshold: u32,
    pub capture_typed_text: bool,
    /// Keep whole screens instead of cropping each frame to the window being worked in.
    pub whole_screen: bool,
    /// Asks the OS which window is in front; a click re-checks it before anything is kept.
    pub window_probe: fn() -> Option<ActiveWindow>,
    /// Whether a point is on Handoff itself (its menu bar icon, menu or windows).
    pub on_handoff: fn(f64, f64) -> bool,
    /// Whether the focused control is a password field: keys are not kept while it is.
    pub password_probe: fn() -> bool,
    /// Whether this desktop can tell a password field has the focus at all. Where it cannot,
    /// typed text is not kept, whatever `capture_typed_text` says.
    pub password_fields_recognised: fn() -> bool,
}

/// A click outside the window being worked in (a menu, a popover, another window) widens the
/// frame by this much around the click, so its marker lands on the image.
const CLICK_BOX: (u32, u32) = (320, 160);

impl SessionConfig {
    pub fn new(run_id: i64, run_dir: PathBuf, exclusions: ExclusionSet) -> Self {
        SessionConfig {
            run_id,
            run_dir,
            exclusions,
            heartbeat: Duration::from_secs(2),
            click_delay: Duration::from_millis(120),
            click_debounce: Duration::from_millis(150),
            window_poll: Duration::from_millis(250),
            window_settle: Duration::from_millis(400),
            dedupe_threshold: 10,
            capture_typed_text: false,
            whole_screen: false,
            window_probe: active_window,
            on_handoff: crate::target::is_handoff_at,
            password_probe: crate::target::password_field_focused,
            password_fields_recognised: crate::target::password_fields_recognised,
        }
    }
}

enum Control {
    Pause,
    Resume,
    Stop,
}

pub struct Session {
    ctrl: Sender<Control>,
    join: Option<JoinHandle<()>>,
    shared: Arc<Mutex<StatusEvent>>,
}

impl Session {
    pub fn start(config: SessionConfig, sink: impl CaptureSink) -> anyhow::Result<Session> {
        std::fs::create_dir_all(&config.run_dir)?;
        let (ctrl_tx, ctrl_rx) = unbounded();
        let shared = Arc::new(Mutex::new(StatusEvent {
            run_id: config.run_id,
            state: CaptureState::Recording,
            app: String::new(),
            title: String::new(),
            frames: 0,
            events: 0,
            excluded_by: None,
            elapsed_active_ms: 0,
            started_at: crate::now_ms(),
            window_tracking: true,
        }));
        let worker_shared = shared.clone();
        let join = std::thread::Builder::new()
            .name("handoff-session".into())
            .spawn(move || {
                let mut w = Worker::new(config, Box::new(sink), worker_shared);
                w.run(ctrl_rx);
            })?;
        Ok(Session {
            ctrl: ctrl_tx,
            join: Some(join),
            shared,
        })
    }

    pub fn pause(&self) {
        let _ = self.ctrl.send(Control::Pause);
    }

    pub fn resume(&self) {
        let _ = self.ctrl.send(Control::Resume);
    }

    /// Stop capturing, close open pauses and wait for the worker to finish writing.
    pub fn stop(mut self) -> StatusEvent {
        let _ = self.ctrl.send(Control::Stop);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
        self.shared.lock().unwrap().clone()
    }

    pub fn status(&self) -> StatusEvent {
        self.shared.lock().unwrap().clone()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.ctrl.send(Control::Stop);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

struct Worker {
    cfg: SessionConfig,
    sink: Box<dyn CaptureSink>,
    shared: Arc<Mutex<StatusEvent>>,
    deduper: Deduper,
    window: ActiveWindow,
    window_tracking: bool,
    user_paused: bool,
    user_pause_id: Option<i64>,
    exclusion_pause: Option<(i64, String)>,
    /// A password field has the focus.
    password_field: bool,
    /// Start of the current effective pause (user or exclusion), for elapsed-time tracking.
    pause_started: Option<i64>,
    paused_total_ms: i64,
    frame_seq: u32,
    last_click_grab: Option<Instant>,
    key_count: u32,
    key_count_started: Option<i64>,
    /// Time of the latest key in the burst: a burst ends after a second without keys.
    key_last: Option<i64>,
    typed: String,
    /// The scroll under way: kept as one event once it pauses.
    scroll: Option<ScrollBurst>,
    /// Where and when the left button went down, until it comes up.
    press: Option<(i64, f64, f64)>,
    /// The drag under way, once the pointer has moved far enough with the button down.
    drag: Option<DragClip>,
}

/// A drag being filmed: quick frames while it lasts, for a short clip in the guide.
struct DragClip {
    started: i64,
    from: (f64, f64),
    frames: u32,
    last_grab: Option<Instant>,
}

/// A press that moves this far (points) is a drag, not a click.
const DRAG_MIN: f64 = 40.0;
/// Frames during a drag: one this often, at most this many (four seconds).
const CLIP_EVERY: Duration = Duration::from_millis(200);
const CLIP_FRAMES: u32 = 20;

/// Scrolling joined into one movement, like a burst of keys.
struct ScrollBurst {
    started: i64,
    last: i64,
    at: Option<(i32, i32)>,
    dx: f64,
    dy: f64,
    app: String,
    title: String,
}

/// Scrolling shorter than this (points) is a nudge, not a move to another part of the page.
const SCROLL_MIN: f64 = 40.0;
/// A scroll ends after this long without scrolling.
const SCROLL_PAUSE_MS: i64 = 700;

/// Which way a scroll went, and how far, in points.
fn scroll_direction(dx: f64, dy: f64) -> (&'static str, i64) {
    if dy.abs() >= dx.abs() {
        (if dy < 0.0 { "down" } else { "up" }, dy.abs().round() as i64)
    } else {
        (if dx > 0.0 { "right" } else { "left" }, dx.abs().round() as i64)
    }
}

impl Worker {
    fn new(mut cfg: SessionConfig, sink: Box<dyn CaptureSink>, shared: Arc<Mutex<StatusEvent>>) -> Self {
        let deduper = Deduper::new(cfg.dedupe_threshold);
        if cfg.capture_typed_text && !(cfg.password_fields_recognised)() {
            // A password could not be told from other typing: keep counts, never the text.
            cfg.capture_typed_text = false;
            tracing::warn!("typed text is not kept: this desktop cannot tell when a password field has the focus");
        }
        Worker {
            cfg,
            sink,
            shared,
            deduper,
            window: ActiveWindow::default(),
            window_tracking: true,
            user_paused: false,
            user_pause_id: None,
            exclusion_pause: None,
            password_field: false,
            pause_started: None,
            paused_total_ms: 0,
            frame_seq: 0,
            last_click_grab: None,
            key_count: 0,
            key_count_started: None,
            key_last: None,
            typed: String::new(),
            scroll: None,
            press: None,
            drag: None,
        }
    }

    fn run(&mut self, ctrl: Receiver<Control>) {
        // Input is read for as long as this subscription lives: the length of the recording.
        let input = input::subscribe();
        let (win_tx, win_rx) = bounded::<Option<ActiveWindow>>(4);
        let (pw_tx, pw_rx) = bounded::<bool>(4);
        let password_probe = self.cfg.password_probe;
        let poll = self.cfg.window_poll;
        let (stop_tx, stop_rx) = bounded::<()>(1);
        let poller = std::thread::Builder::new()
            .name("handoff-window".into())
            .spawn(move || {
                let mut last: Option<ActiveWindow> = None;
                let mut in_password = false;
                loop {
                    if stop_rx.recv_timeout(poll).is_ok() {
                        break;
                    }
                    let pw = password_probe();
                    if pw != in_password {
                        in_password = pw;
                        if pw_tx.send(pw).is_err() {
                            break;
                        }
                    }
                    let now = active_window();
                    let changed = match (&now, &last) {
                        (Some(a), Some(b)) => !a.same_window(b),
                        (None, None) => false,
                        _ => true,
                    };
                    if changed && win_tx.send(now.clone()).is_err() {
                        break;
                    }
                    last = now;
                }
            })
            .expect("spawn window poller");

        let heartbeat = tick(self.cfg.heartbeat);
        let flush = tick(Duration::from_secs(1));

        // Initial window and first frame.
        self.on_window(active_window());

        loop {
            select! {
                recv(ctrl) -> c => match c {
                    Ok(Control::Pause) => self.set_user_paused(true),
                    Ok(Control::Resume) => self.set_user_paused(false),
                    Ok(Control::Stop) | Err(_) => break,
                },
                recv(input.rx) -> ev => match ev {
                    Ok(ev) => self.on_input(ev),
                    Err(_) => {}
                },
                recv(win_rx) -> w => if let Ok(w) = w { self.on_window(w) },
                recv(pw_rx) -> p => if let Ok(p) = p { self.on_password_field(p) },
                recv(heartbeat) -> _ => self.on_heartbeat(),
                recv(flush) -> _ => {
                    self.flush_keys(false);
                    self.flush_scroll(false);
                }
            }
        }

        let _ = stop_tx.send(());
        let _ = poller.join();
        self.finish();
    }

    // ---- state ----

    fn recording(&self) -> bool {
        !self.user_paused && self.exclusion_pause.is_none()
    }

    /// Handoff or a system prompt is in front: the clock runs but nothing is captured.
    fn ignoring(&self) -> bool {
        crate::exclusions::is_ignored_app(&self.window.app)
    }

    fn state(&self) -> CaptureState {
        if self.exclusion_pause.is_some() {
            CaptureState::PausedByExclusion
        } else if self.user_paused {
            CaptureState::PausedByUser
        } else {
            CaptureState::Recording
        }
    }

    fn elapsed_active(&self, now: i64) -> i64 {
        let started = self.shared.lock().unwrap().started_at;
        let current_pause = self.pause_started.map(|p| now - p).unwrap_or(0);
        (now - started - self.paused_total_ms - current_pause).max(0)
    }

    fn update_pause_clock(&mut self, now: i64) {
        let paused = !self.recording();
        match (paused, self.pause_started) {
            (true, None) => self.pause_started = Some(now),
            (false, Some(p)) => {
                self.paused_total_ms += now - p;
                self.pause_started = None;
            }
            _ => {}
        }
    }

    fn publish_status(&mut self, final_state: Option<CaptureState>) {
        let now = crate::now_ms();
        let elapsed = self.elapsed_active(now);
        let snapshot = {
            let mut s = self.shared.lock().unwrap();
            s.state = final_state.unwrap_or_else(|| self.state());
            s.app = self.window.app.clone();
            s.title = self.window.title.clone();
            s.excluded_by = self.exclusion_pause.as_ref().map(|(_, l)| l.clone());
            s.elapsed_active_ms = elapsed;
            s.window_tracking = self.window_tracking;
            s.clone()
        };
        self.sink.status(&snapshot);
    }

    fn set_user_paused(&mut self, paused: bool) {
        if self.user_paused == paused {
            return;
        }
        let now = crate::now_ms();
        self.flush_keys(true);
        self.user_paused = paused;
        if paused {
            self.user_pause_id = self
                .sink
                .pause_started(self.cfg.run_id, now, "user")
                .map_err(|e| tracing::warn!(error = %e, "pause_started"))
                .ok();
        } else if let Some(id) = self.user_pause_id.take() {
            if let Err(e) = self.sink.pause_ended(id, now) {
                tracing::warn!(error = %e, "pause_ended");
            }
        }
        self.update_pause_clock(now);
        if !paused && !self.ignoring() {
            // Resume with a fresh frame so the guide shows where the user picked up.
            self.deduper.reset();
            self.grab(FrameTrigger::Window, now);
        }
        self.publish_status(None);
    }

    // ---- signals ----

    fn on_window(&mut self, w: Option<ActiveWindow>) {
        // With window tracking working, "no window" is a moment between windows (a document just
        // closed, an app with no window open yet): keep the last window instead of capturing an
        // unnamed frame. Platforms that never report windows still capture as before.
        if w.is_none() && self.window_tracking && !self.window.app.is_empty() {
            return;
        }
        let now = crate::now_ms();
        self.flush_keys(true);
        self.flush_scroll(true);
        self.window_tracking = w.is_some();
        self.window = w.unwrap_or_default();
        self.apply_exclusions(now);
        if self.recording() && !self.ignoring() {
            self.settle_window(now);
        }

        if self.recording() && !self.ignoring() {
            self.record_event(NewEvent {
                run_id: self.cfg.run_id,
                ts: now,
                kind: "window_change".into(),
                x: None,
                y: None,
                button: None,
                keys: None,
                app: self.window.app.clone(),
                window_title: self.window.title.clone(),
                payload: None,
            });
            self.grab(FrameTrigger::Window, now);
        }
        self.publish_status(None);
    }

    /// A password field gained or lost the focus. While one has it no key is kept: not counted,
    /// not as text, not as a shortcut. Screenshots, clicks and the clock carry on: the form
    /// shows dots, and signing in is a step the person taking over needs.
    fn on_password_field(&mut self, focused: bool) {
        if focused != self.password_field {
            self.flush_keys(true);
            self.password_field = focused;
        }
    }

    /// Give a window that has just come to the front a moment to name itself, then judge it by
    /// the name it has now: Safari shows a page in a new tab while the tab is still "Untitled",
    /// and only the later title matches an exclusion such as "payslip".
    fn settle_window(&mut self, now: i64) {
        if self.cfg.window_settle.is_zero() || !self.window_tracking {
            return;
        }
        std::thread::sleep(self.cfg.window_settle);
        if let Some(w) = (self.cfg.window_probe)() {
            if w.app != self.window.app || w.title != self.window.title {
                self.window = w;
                self.apply_exclusions(now);
            }
        }
    }

    /// Open, switch or close the exclusion pause for the window in front.
    fn apply_exclusions(&mut self, now: i64) {
        let hit = self
            .cfg
            .exclusions
            .matches(&self.window.app, &self.window.title)
            .map(|r| r.label());
        match (hit, self.exclusion_pause.take()) {
            (Some(label), None) => {
                let reason = format!("exclusion:{label}");
                let id = self
                    .sink
                    .pause_started(self.cfg.run_id, now, &reason)
                    .map_err(|e| tracing::warn!(error = %e, "pause_started"))
                    .unwrap_or(-1);
                self.exclusion_pause = Some((id, label));
            }
            (Some(label), Some((id, old))) if old != label => {
                let _ = self.sink.pause_ended(id, now);
                let reason = format!("exclusion:{label}");
                let id = self
                    .sink
                    .pause_started(self.cfg.run_id, now, &reason)
                    .unwrap_or(-1);
                self.exclusion_pause = Some((id, label));
            }
            (Some(_), Some(same)) => self.exclusion_pause = Some(same),
            (None, Some((id, _))) => {
                if let Err(e) = self.sink.pause_ended(id, now) {
                    tracing::warn!(error = %e, "pause_ended");
                }
                self.deduper.reset();
            }
            (None, None) => {}
        }
        self.update_pause_clock(now);
    }

    fn on_input(&mut self, ev: InputEvent) {
        // Keys into a password field are never kept. Ask on each key as well as in the poller,
        // so the first keys after the field is clicked are not kept either.
        if let InputEvent::Key { .. } = ev {
            if self.password_field || (self.cfg.password_probe)() {
                self.on_password_field(true);
                return;
            }
        }
        if !self.recording() || self.ignoring() {
            return;
        }
        match ev {
            InputEvent::Scroll { ts, x, y, dx, dy } => {
                let pos = (x.is_finite() && y.is_finite()).then(|| (x.round() as i32, y.round() as i32));
                if pos.is_some() && (self.cfg.on_handoff)(x, y) {
                    return;
                }
                if self.scroll.as_ref().is_some_and(|b| b.app != self.window.app || b.title != self.window.title) {
                    self.flush_scroll(true);
                }
                let b = self.scroll.get_or_insert_with(|| ScrollBurst {
                    started: ts,
                    last: ts,
                    at: pos,
                    dx: 0.0,
                    dy: 0.0,
                    app: self.window.app.clone(),
                    title: self.window.title.clone(),
                });
                b.last = ts;
                b.dx += dx;
                b.dy += dy;
            }
            InputEvent::Drag { x, y, .. } => {
                if !(x.is_finite() && y.is_finite()) {
                    return;
                }
                let Some((t0, x0, y0)) = self.press else { return };
                if self.drag.is_none() && ((x - x0).powi(2) + (y - y0).powi(2)).sqrt() >= DRAG_MIN {
                    self.drag = Some(DragClip { started: t0, from: (x0, y0), frames: 0, last_grab: None });
                }
                let due = self
                    .drag
                    .as_ref()
                    .is_some_and(|d| d.frames < CLIP_FRAMES && d.last_grab.is_none_or(|t| t.elapsed() >= CLIP_EVERY));
                if due {
                    self.grab_clip_frame((x, y));
                }
            }
            InputEvent::Release { ts, x, y } => {
                self.press = None;
                let Some(d) = self.drag.take() else { return };
                let (x, y) = if x.is_finite() && y.is_finite() { (x, y) } else { d.from };
                self.record_event(NewEvent {
                    run_id: self.cfg.run_id,
                    ts: d.started,
                    kind: "drag".into(),
                    x: Some(d.from.0.round() as i32),
                    y: Some(d.from.1.round() as i32),
                    button: Some("left".into()),
                    keys: None,
                    app: self.window.app.clone(),
                    window_title: self.window.title.clone(),
                    payload: Some(
                        serde_json::json!({ "to": [x.round() as i32, y.round() as i32], "ms": ts - d.started, "frames": d.frames + 1 })
                            .to_string(),
                    ),
                });
                // Where it ended.
                self.drag = Some(d);
                self.grab_clip_frame((x, y));
                self.drag = None;
            }
            InputEvent::Click { ts, x, y, button } => {
                self.flush_keys(true);
                self.flush_scroll(true);
                if button == "left" && x.is_finite() && y.is_finite() && !(self.cfg.on_handoff)(x, y) {
                    self.press = Some((ts, x, y));
                    self.drag = None;
                }
                // Where the click was, when the platform says (Wayland mostly does not).
                let pos = (x.is_finite() && y.is_finite()).then(|| (x.round() as i32, y.round() as i32));
                // Handoff's own menu bar icon, menu and windows are not part of the task. The app
                // in front does not change when its menu bar icon is clicked, so ask what is
                // under the pointer.
                if pos.is_some() && (self.cfg.on_handoff)(x, y) {
                    return;
                }
                // The control under the pointer, while it is still there.
                let target = pos.and_then(|_| crate::target::target_at(x, y));
                let debounced = self
                    .last_click_grab
                    .map(|t| t.elapsed() < self.cfg.click_debounce)
                    .unwrap_or(false);
                if !debounced {
                    std::thread::sleep(self.cfg.click_delay);
                }
                // The click may have brought another window to the front before the window poller
                // noticed: ask again, so a click into an excluded window is never kept and the
                // frame shows the window that was clicked.
                let win = self
                    .window_tracking
                    .then(self.cfg.window_probe)
                    .flatten()
                    .unwrap_or_else(|| self.window.clone());
                if crate::exclusions::is_ignored_app(&win.app)
                    || self.cfg.exclusions.matches(&win.app, &win.title).is_some()
                {
                    return;
                }
                self.record_event(NewEvent {
                    run_id: self.cfg.run_id,
                    ts,
                    kind: "click".into(),
                    x: pos.map(|p| p.0),
                    y: pos.map(|p| p.1),
                    button: Some(button.to_string()),
                    keys: None,
                    app: win.app.clone(),
                    window_title: win.title.clone(),
                    payload: target.map(|t| serde_json::json!({ "target": t }).to_string()),
                });
                if !debounced {
                    self.last_click_grab = Some(Instant::now());
                    // Capture the monitor that was clicked, so the click lands on the frame and
                    // its marker can be drawn; without a position, the window that was clicked.
                    let at = pos.unwrap_or_else(|| win.centre());
                    let area = self.frame_area(&win, pos);
                    let exactly_window = area == Some(Rect::new(win.x, win.y, win.w, win.h));
                    self.grab_at(FrameTrigger::Click, crate::now_ms(), at, area, exactly_window);
                }
            }
            InputEvent::Key {
                ts,
                key,
                modifiers,
                text,
            } => {
                self.flush_scroll(true);
                let is_shortcut = modifiers.iter().any(|m| *m != "Shift");
                if is_shortcut {
                    self.flush_keys(true);
                    self.record_event(NewEvent {
                        run_id: self.cfg.run_id,
                        ts,
                        kind: "shortcut".into(),
                        x: None,
                        y: None,
                        button: None,
                        keys: Some(input::shortcut_label(&modifiers, &key)),
                        app: self.window.app.clone(),
                        window_title: self.window.title.clone(),
                        payload: None,
                    });
                } else {
                    if self.key_count == 0 {
                        self.key_count_started = Some(ts);
                    }
                    self.key_count += 1;
                    self.key_last = Some(ts);
                    if self.cfg.capture_typed_text {
                        match (key.as_str(), text) {
                            ("Return", _) => self.typed.push('\n'),
                            ("Backspace", _) => {
                                self.typed.pop();
                            }
                            (_, Some(t)) if !t.is_empty() && !t.chars().any(char::is_control) => {
                                self.typed.push_str(&t)
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
    }

    fn on_heartbeat(&mut self) {
        if !self.recording() || self.ignoring() {
            self.publish_status(None);
            return;
        }
        self.grab(FrameTrigger::Heartbeat, crate::now_ms());
        self.publish_status(None);
    }

    /// Write out the pending key count (and typed text) as one event. With `force` false the
    /// burst is only flushed after a second without keys (or once it is very long), so text
    /// typed in one go stays in one piece: redaction can only recognise an email address or a
    /// card number it sees whole.
    fn flush_keys(&mut self, force: bool) {
        if self.key_count == 0 {
            return;
        }
        let now = crate::now_ms();
        let started = self.key_count_started.unwrap_or(now);
        let last = self.key_last.unwrap_or(started);
        let long = now - started >= 30_000 || self.typed.chars().count() >= 500;
        if !force && now - last < 1000 && !long {
            return;
        }
        let payload = if self.cfg.capture_typed_text && !self.typed.is_empty() {
            Some(
                serde_json::json!({ "count": self.key_count, "text": self.typed }).to_string(),
            )
        } else {
            Some(serde_json::json!({ "count": self.key_count }).to_string())
        };
        self.record_event(NewEvent {
            run_id: self.cfg.run_id,
            ts: started,
            kind: if self.cfg.capture_typed_text && !self.typed.is_empty() {
                "typed".into()
            } else {
                "keycount".into()
            },
            x: None,
            y: None,
            button: None,
            keys: None,
            app: self.window.app.clone(),
            window_title: self.window.title.clone(),
            payload,
        });
        self.key_count = 0;
        self.key_count_started = None;
        self.key_last = None;
        self.typed.clear();
    }

    /// A frame for the drag's clip, of the window being worked in, taken at once (no click delay,
    /// never dropped as a duplicate).
    fn grab_clip_frame(&mut self, at: (f64, f64)) {
        let win = self.window.clone();
        let area = self.frame_area(&win, None);
        self.grab_at(FrameTrigger::Clip, crate::now_ms(), (at.0.round() as i32, at.1.round() as i32), area, area.is_some());
        if let Some(d) = self.drag.as_mut() {
            d.frames += 1;
            d.last_grab = Some(Instant::now());
        }
    }

    /// Keep the scroll under way as one event once it has paused (or `force`), with a frame of
    /// where it stopped. A nudge is dropped.
    fn flush_scroll(&mut self, force: bool) {
        let now = crate::now_ms();
        match &self.scroll {
            Some(b) if force || now - b.last >= SCROLL_PAUSE_MS => {}
            _ => return,
        }
        let b = self.scroll.take().expect("checked");
        if b.dx.abs().max(b.dy.abs()) < SCROLL_MIN || !self.recording() || self.ignoring() {
            return;
        }
        let (direction, distance) = scroll_direction(b.dx, b.dy);
        self.record_event(NewEvent {
            run_id: self.cfg.run_id,
            ts: b.started,
            kind: "scroll".into(),
            x: b.at.map(|p| p.0),
            y: b.at.map(|p| p.1),
            button: None,
            keys: None,
            app: b.app,
            window_title: b.title,
            payload: Some(serde_json::json!({ "direction": direction, "distance": distance }).to_string()),
        });
        // Where the scroll ended: the step's picture of that part of the page.
        self.grab(FrameTrigger::Heartbeat, now);
    }

    // ---- output ----

    fn record_event(&mut self, ev: NewEvent) {
        match self.sink.event(ev) {
            Ok(_) => self.shared.lock().unwrap().events += 1,
            Err(e) => tracing::warn!(error = %e, "event"),
        }
    }

    fn grab(&mut self, trigger: FrameTrigger, ts: i64) {
        let centre = self.window.centre();
        let area = self.frame_area(&self.window.clone(), None);
        // Without a click to take in, the area is the window itself.
        self.grab_at(trigger, ts, centre, area, area.is_some());
    }

    /// What a frame shows: the window being worked in, widened to take in a click outside it.
    /// `None` (the whole monitor) when whole screens are wanted or the window's size is unknown,
    /// as on desktops that do not report windows.
    fn frame_area(&self, win: &ActiveWindow, click: Option<(i32, i32)>) -> Option<Rect> {
        if self.cfg.whole_screen || win.w == 0 || win.h == 0 {
            return None;
        }
        let area = Rect::new(win.x, win.y, win.w, win.h);
        Some(match click {
            Some((x, y)) if !area.contains(x, y) => {
                area.union(&Rect::around(x, y, CLICK_BOX.0, CLICK_BOX.1))
            }
            _ => area,
        })
    }

    /// Screenshot the monitor containing `(x, y)` in global coordinates, cropped to `area`.
    /// `window`: the area is exactly the window, so its rounded corners show the desktop.
    fn grab_at(&mut self, trigger: FrameTrigger, ts: i64, (x, y): (i32, i32), area: Option<Rect>, window: bool) {
        let shot = match screen::capture_area((x, y), area, window) {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!(error = %e, "screenshot failed");
                return;
            }
        };
        // The window in front may have changed, or named itself, while the screenshot was taken:
        // never keep one of a window that is excluded now.
        if self.window_tracking {
            if let Some(w) = (self.cfg.window_probe)() {
                if crate::exclusions::is_ignored_app(&w.app) || self.cfg.exclusions.matches(&w.app, &w.title).is_some() {
                    return;
                }
            }
        }
        let hash = self.deduper.hash(&shot.image);
        if trigger == FrameTrigger::Heartbeat && self.deduper.is_duplicate(&hash) {
            return;
        }
        let bytes = match screen::encode_webp(&shot.image) {
            Ok(b) => b,
            Err(e) => {
                tracing::warn!(error = %e, "encode failed");
                return;
            }
        };
        self.frame_seq += 1;
        let name = format!("{:04}.webp", self.frame_seq);
        if let Err(e) = std::fs::write(self.cfg.run_dir.join(&name), bytes) {
            tracing::warn!(error = %e, "write frame");
            return;
        }
        let (w, h) = shot.image.dimensions();
        let frame = NewFrame {
            run_id: self.cfg.run_id,
            ts,
            path: name,
            phash: hash_string(&hash),
            app: self.window.app.clone(),
            window_title: self.window.title.clone(),
            w,
            h,
            trigger,
            mon_x: shot.mon_x,
            mon_y: shot.mon_y,
            mon_w: shot.mon_w,
            mon_h: shot.mon_h,
        };
        match self.sink.frame(frame) {
            Ok(_) => {
                self.deduper.keep(hash);
                self.shared.lock().unwrap().frames += 1;
            }
            Err(e) => tracing::warn!(error = %e, "frame"),
        }
    }

    fn finish(&mut self) {
        let now = crate::now_ms();
        self.flush_keys(true);
        self.flush_scroll(true);
        if let Some(id) = self.user_pause_id.take() {
            let _ = self.sink.pause_ended(id, now);
        }
        if let Some((id, _)) = self.exclusion_pause.take() {
            let _ = self.sink.pause_ended(id, now);
        }
        self.user_paused = false;
        self.update_pause_clock(now);
        self.publish_status(Some(CaptureState::Stopped));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as StdMutex;

    #[derive(Default)]
    struct MemSink {
        frames: StdMutex<Vec<NewFrame>>,
        events: StdMutex<Vec<NewEvent>>,
        pauses: StdMutex<Vec<(i64, String, Option<i64>)>>,
    }

    impl CaptureSink for Arc<MemSink> {
        fn frame(&self, frame: NewFrame) -> anyhow::Result<i64> {
            let mut f = self.frames.lock().unwrap();
            f.push(frame);
            Ok(f.len() as i64)
        }
        fn event(&self, event: NewEvent) -> anyhow::Result<i64> {
            let mut e = self.events.lock().unwrap();
            e.push(event);
            Ok(e.len() as i64)
        }
        fn pause_started(&self, _run_id: i64, ts: i64, reason: &str) -> anyhow::Result<i64> {
            let mut p = self.pauses.lock().unwrap();
            p.push((ts, reason.to_string(), None));
            Ok(p.len() as i64)
        }
        fn pause_ended(&self, pause_id: i64, ts: i64) -> anyhow::Result<()> {
            let mut p = self.pauses.lock().unwrap();
            p[(pause_id - 1) as usize].2 = Some(ts);
            Ok(())
        }
    }

    fn worker(sink: Arc<MemSink>, exclusions: ExclusionSet) -> Worker {
        let dir = std::env::temp_dir().join(format!("handoff-test-{}", std::process::id()));
        let mut cfg = SessionConfig::new(1, dir, exclusions);
        cfg.window_probe = || None;
        cfg.window_settle = Duration::ZERO;
        cfg.on_handoff = |_, _| false;
        cfg.password_probe = || false;
        cfg.password_fields_recognised = || true;
        let shared = Arc::new(Mutex::new(StatusEvent {
            run_id: 1,
            state: CaptureState::Recording,
            app: String::new(),
            title: String::new(),
            frames: 0,
            events: 0,
            excluded_by: None,
            elapsed_active_ms: 0,
            started_at: crate::now_ms(),
            window_tracking: true,
        }));
        Worker::new(cfg, Box::new(sink), shared)
    }

    fn win(app: &str, title: &str) -> Option<ActiveWindow> {
        Some(ActiveWindow {
            app: app.into(),
            title: title.into(),
            x: 0,
            y: 0,
            w: 0,
            h: 0,
        })
    }

    #[test]
    fn exclusion_opens_and_closes_pause_and_drops_input() {
        let sink = Arc::new(MemSink::default());
        let set = ExclusionSet::new(vec![crate::exclusions::Rule::new(
            handoff_store::ExclusionKind::App,
            "Mail",
            handoff_store::ExclusionMode::Pause,
        )]);
        let mut w = worker(sink.clone(), set);
        w.on_window(win("Mail", "Inbox"));
        assert_eq!(w.state(), CaptureState::PausedByExclusion);
        w.on_input(InputEvent::Click {
            ts: 1,
            x: 1.0,
            y: 1.0,
            button: "left",
        });
        assert!(sink.events.lock().unwrap().is_empty(), "input dropped while excluded");
        assert_eq!(sink.pauses.lock().unwrap().len(), 1);
        assert!(sink.pauses.lock().unwrap()[0].1.starts_with("exclusion:Mail"));

        w.on_window(win("Safari", "Weather"));
        assert_eq!(w.state(), CaptureState::Recording);
        assert!(sink.pauses.lock().unwrap()[0].2.is_some(), "pause closed");
        let events = sink.events.lock().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "window_change");
        assert_eq!(events[0].app, "Safari");
    }

    #[test]
    fn a_new_tab_that_names_itself_late_is_still_excluded() {
        let sink = Arc::new(MemSink::default());
        let set = ExclusionSet::new(vec![crate::exclusions::Rule::new(
            handoff_store::ExclusionKind::TitleRegex,
            "payslip",
            handoff_store::ExclusionMode::Pause,
        )]);
        let mut w = worker(sink.clone(), set);
        // The poller sees the new tab while it is still "Untitled"; a moment later it has its
        // page's title.
        w.cfg.window_settle = Duration::from_millis(1);
        w.cfg.window_probe = || Some(at("Safari", "payslip-october-2026.pdf", 0, 0, 400, 300));
        w.on_window(win("Safari", "Untitled"));
        assert_eq!(w.state(), CaptureState::PausedByExclusion);
        assert!(sink.events.lock().unwrap().is_empty(), "nothing kept of the untitled tab");
        assert_eq!(sink.pauses.lock().unwrap().len(), 1);
    }

    #[test]
    fn handoff_and_system_prompts_are_not_captured_but_time_runs() {
        let sink = Arc::new(MemSink::default());
        let mut w = worker(sink.clone(), ExclusionSet::default());
        w.on_window(win("Handoff", "Handoff"));
        assert_eq!(w.state(), CaptureState::Recording, "no pause for Handoff itself");
        w.on_input(InputEvent::Click {
            ts: 1,
            x: 1.0,
            y: 1.0,
            button: "left",
        });
        w.on_window(win("UserNotificationCenter", ""));
        assert!(sink.events.lock().unwrap().is_empty(), "nothing captured");
        assert!(sink.pauses.lock().unwrap().is_empty(), "and no pause logged");

        w.on_window(win("TextEdit", "notes.txt"));
        let events = sink.events.lock().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].app, "TextEdit");
    }

    #[test]
    fn a_moment_without_a_window_is_not_captured() {
        let sink = Arc::new(MemSink::default());
        let mut w = worker(sink.clone(), ExclusionSet::default());
        w.on_window(win("TextEdit", "notes.txt"));
        w.on_window(None);
        assert_eq!(w.window.app, "TextEdit", "keeps the last window");
        w.on_window(win("Safari", "Portal"));
        let events = sink.events.lock().unwrap();
        let apps: Vec<&str> = events.iter().map(|e| e.app.as_str()).collect();
        assert_eq!(apps, vec!["TextEdit", "Safari"], "no event for the gap");
    }

    #[test]
    fn platforms_without_window_tracking_still_capture() {
        let sink = Arc::new(MemSink::default());
        let mut w = worker(sink.clone(), ExclusionSet::default());
        w.on_window(None);
        assert!(!w.window_tracking);
        assert_eq!(sink.events.lock().unwrap().len(), 1, "window_change still recorded");
    }

    #[test]
    fn user_pause_is_recorded_and_elapsed_excludes_it() {
        let sink = Arc::new(MemSink::default());
        let mut w = worker(sink.clone(), ExclusionSet::default());
        w.set_user_paused(true);
        assert_eq!(w.state(), CaptureState::PausedByUser);
        std::thread::sleep(Duration::from_millis(30));
        w.set_user_paused(false);
        let pauses = sink.pauses.lock().unwrap();
        assert_eq!(pauses.len(), 1);
        assert_eq!(pauses[0].1, "user");
        assert!(pauses[0].2.is_some());
        assert!(w.paused_total_ms >= 25);
    }

    #[test]
    fn shortcuts_and_key_counts() {
        let sink = Arc::new(MemSink::default());
        let mut w = worker(sink.clone(), ExclusionSet::default());
        w.window_tracking = true;
        w.on_input(InputEvent::Key {
            ts: 10,
            key: "S".into(),
            modifiers: vec!["Ctrl"],
            text: Some("s".into()),
        });
        for ch in ["h", "i"] {
            w.on_input(InputEvent::Key {
                ts: 20,
                key: ch.to_uppercase(),
                modifiers: vec![],
                text: Some(ch.into()),
            });
        }
        w.flush_keys(true);
        let events = sink.events.lock().unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].kind, "shortcut");
        assert_eq!(events[0].keys.as_deref(), Some("Ctrl+S"));
        assert_eq!(events[1].kind, "keycount");
        assert_eq!(events[1].payload.as_deref(), Some(r#"{"count":2}"#));
    }

    #[test]
    fn no_typed_text_where_password_fields_cannot_be_recognised() {
        let w = worker(Arc::new(MemSink::default()), ExclusionSet::default());
        let mut cfg = w.cfg.clone();
        cfg.capture_typed_text = true;
        cfg.password_fields_recognised = || false;
        let w = Worker::new(cfg, Box::new(Arc::new(MemSink::default())), w.shared.clone());
        assert!(!w.cfg.capture_typed_text);
    }

    #[test]
    fn a_drag_is_kept_with_where_it_went_and_a_click_is_not_a_drag() {
        let sink = Arc::new(MemSink::default());
        let mut w = worker(sink.clone(), ExclusionSet::default());
        w.on_input(InputEvent::Click { ts: 1_000, x: 100.0, y: 100.0, button: "left" });
        w.on_input(InputEvent::Drag { ts: 1_050, x: 110.0, y: 100.0 });
        assert!(w.drag.is_none(), "not far enough yet");
        w.on_input(InputEvent::Drag { ts: 1_100, x: 300.0, y: 180.0 });
        assert!(w.drag.is_some());
        w.on_input(InputEvent::Release { ts: 1_900, x: 320.0, y: 200.0 });
        assert!(w.drag.is_none() && w.press.is_none());
        let events = sink.events.lock().unwrap();
        let d = events.iter().find(|e| e.kind == "drag").expect("a drag event");
        assert_eq!((d.ts, d.x, d.y), (1_000, Some(100), Some(100)));
        let p: serde_json::Value = serde_json::from_str(d.payload.as_deref().unwrap()).unwrap();
        assert_eq!((p["to"][0].as_i64(), p["ms"].as_i64()), (Some(320), Some(900)));
        drop(events);
        // A click and release in place is no drag.
        w.on_input(InputEvent::Click { ts: 2_000, x: 50.0, y: 50.0, button: "left" });
        w.on_input(InputEvent::Release { ts: 2_100, x: 51.0, y: 50.0 });
        assert_eq!(sink.events.lock().unwrap().iter().filter(|e| e.kind == "drag").count(), 1);
    }

    #[test]
    fn scrolling_is_kept_as_one_movement_before_the_click() {
        let sink = Arc::new(MemSink::default());
        let mut w = worker(sink.clone(), ExclusionSet::default());
        // A trackpad scroll arrives as many small movements.
        let now = crate::now_ms();
        for i in 0..20 {
            w.on_input(InputEvent::Scroll { ts: now + i, x: 300.0, y: 400.0, dx: 0.0, dy: -30.0 });
        }
        w.flush_scroll(false);
        assert!(sink.events.lock().unwrap().is_empty(), "the scroll has not paused yet");
        w.on_input(InputEvent::Click { ts: now + 500, x: 300.0, y: 400.0, button: "left" });
        let events = sink.events.lock().unwrap();
        assert_eq!(events[0].kind, "scroll", "before the click it led to");
        assert_eq!(events[0].ts, now);
        assert_eq!(events[0].payload.as_deref(), Some(r#"{"direction":"down","distance":600}"#));
        assert_eq!(events[1].kind, "click");
    }

    #[test]
    fn a_nudge_is_not_a_scroll() {
        let sink = Arc::new(MemSink::default());
        let mut w = worker(sink.clone(), ExclusionSet::default());
        w.on_input(InputEvent::Scroll { ts: 1, x: 0.0, y: 0.0, dx: 0.0, dy: 12.0 });
        w.flush_scroll(true);
        assert!(sink.events.lock().unwrap().is_empty());
        assert_eq!(scroll_direction(0.0, 120.0), ("up", 120));
        assert_eq!(scroll_direction(-200.0, 10.0), ("left", 200));
    }

    #[test]
    fn a_burst_ends_only_after_a_pause() {
        let sink = Arc::new(MemSink::default());
        let mut w = worker(sink.clone(), ExclusionSet::default());
        w.cfg.capture_typed_text = true;
        let now = crate::now_ms();
        // Typing that began two seconds ago and is still going.
        for (i, ch) in "jane.doe@example.com".chars().enumerate() {
            w.on_input(InputEvent::Key {
                ts: now - 2_000 + i as i64 * 100,
                key: ch.to_string(),
                modifiers: vec![],
                text: Some(ch.to_string()),
            });
        }
        w.key_last = Some(crate::now_ms());
        w.flush_keys(false);
        assert!(sink.events.lock().unwrap().is_empty(), "still typing: not split");
        w.key_last = Some(crate::now_ms() - 1_500);
        w.flush_keys(false);
        let events = sink.events.lock().unwrap();
        assert_eq!(events.len(), 1);
        assert!(events[0].payload.as_ref().unwrap().contains("jane.doe@example.com"));
    }

    #[test]
    fn typed_text_only_when_enabled() {
        let sink = Arc::new(MemSink::default());
        let mut w = worker(sink.clone(), ExclusionSet::default());
        w.cfg.capture_typed_text = true;
        for (k, t) in [("H", "H"), ("I", "i"), ("Backspace", ""), ("Return", "")] {
            w.on_input(InputEvent::Key {
                ts: 1,
                key: k.into(),
                modifiers: vec![],
                text: Some(t.into()),
            });
        }
        w.flush_keys(true);
        let events = sink.events.lock().unwrap();
        assert_eq!(events[0].kind, "typed");
        let v: serde_json::Value = serde_json::from_str(events[0].payload.as_ref().unwrap()).unwrap();
        assert_eq!(v["text"], "H\n");
        assert_eq!(v["count"], 4);
    }

    fn at(app: &str, title: &str, x: i32, y: i32, w: u32, h: u32) -> ActiveWindow {
        ActiveWindow { app: app.into(), title: title.into(), x, y, w, h }
    }

    #[test]
    fn frames_show_the_window_and_a_click_outside_it() {
        let sink = Arc::new(MemSink::default());
        let mut w = worker(sink, ExclusionSet::default());
        let safari = at("Safari", "Portal", 100, 50, 800, 600);
        assert_eq!(w.frame_area(&safari, None), Some(Rect::new(100, 50, 800, 600)));
        assert_eq!(w.frame_area(&safari, Some((500, 300))), Some(Rect::new(100, 50, 800, 600)));
        // A click in the menu bar, above the window: the frame grows to take it in.
        assert_eq!(w.frame_area(&safari, Some((40, 5))), Some(Rect::new(-120, -75, 1020, 725)));
        // Window size unknown: the whole monitor.
        assert_eq!(w.frame_area(&at("Safari", "Portal", 0, 0, 0, 0), None), None);
        w.cfg.whole_screen = true;
        assert_eq!(w.frame_area(&safari, None), None);
    }

    #[test]
    fn a_click_that_brings_an_excluded_window_forward_is_dropped() {
        let sink = Arc::new(MemSink::default());
        let set = ExclusionSet::new(vec![crate::exclusions::Rule::new(
            handoff_store::ExclusionKind::TitleRegex,
            "payslip",
            handoff_store::ExclusionMode::Pause,
        )]);
        let mut w = worker(sink.clone(), set);
        w.cfg.click_delay = Duration::ZERO;
        w.on_window(win("Safari", "Portal"));
        // The poller still says Safari, but the click has already brought the payslip forward.
        w.cfg.window_probe = || Some(at("Preview", "payslip-october.pdf", 0, 0, 400, 300));
        w.on_input(InputEvent::Click { ts: 1, x: 10.0, y: 10.0, button: "left" });
        let events = sink.events.lock().unwrap();
        assert_eq!(events.len(), 1, "only the window change, not the click: {events:?}");
        drop(events);
        // A click that lands in another, allowed window is credited to that window.
        w.cfg.window_probe = || Some(at("Finder", "Invoices", 0, 0, 400, 300));
        w.on_input(InputEvent::Click { ts: 2, x: 10.0, y: 10.0, button: "left" });
        let events = sink.events.lock().unwrap();
        assert_eq!(events.last().map(|e| (e.kind.as_str(), e.app.as_str())), Some(("click", "Finder")));
    }

    #[test]
    fn clicks_on_handoff_itself_are_not_kept() {
        let sink = Arc::new(MemSink::default());
        let mut w = worker(sink.clone(), ExclusionSet::default());
        w.cfg.click_delay = Duration::ZERO;
        w.on_window(win("Finder", "Invoices"));
        // Finder stays in front while Handoff's menu bar icon is clicked.
        w.cfg.on_handoff = |_, y| y < 24.0;
        w.on_input(InputEvent::Click { ts: 1, x: 1900.0, y: 12.0, button: "left" });
        assert_eq!(sink.events.lock().unwrap().len(), 1, "only the window change");
        w.on_input(InputEvent::Click { ts: 2, x: 400.0, y: 300.0, button: "left" });
        assert_eq!(sink.events.lock().unwrap().last().map(|e| e.kind.as_str()), Some("click"));
    }

    #[test]
    fn a_click_without_a_position_is_kept_without_coordinates() {
        let sink = Arc::new(MemSink::default());
        let mut w = worker(sink.clone(), ExclusionSet::default());
        w.cfg.click_delay = Duration::ZERO;
        w.on_window(win("firefox", "Supplier Portal"));
        w.on_input(InputEvent::Click { ts: 1, x: f64::NAN, y: f64::NAN, button: "left" });
        let events = sink.events.lock().unwrap();
        let click = events.iter().find(|e| e.kind == "click").expect("click kept");
        assert_eq!((click.x, click.y), (None, None));
        assert_eq!(click.app, "firefox");
    }

    #[test]
    fn keys_into_a_password_field_are_never_kept() {
        let sink = Arc::new(MemSink::default());
        let mut w = worker(sink.clone(), ExclusionSet::default());
        w.cfg.capture_typed_text = true;
        w.cfg.click_delay = Duration::ZERO;
        w.on_window(win("Safari", "Bank – Sign in"));
        let key = |ts, k: &str| InputEvent::Key { ts, key: k.into(), modifiers: vec![], text: Some(k.to_lowercase()) };
        w.on_input(key(1, "J"));
        // The poller has not noticed yet, but the field has the focus: the first key is not kept.
        w.cfg.password_probe = || true;
        w.on_input(key(2, "S"));
        w.on_input(InputEvent::Key { ts: 3, key: "V".into(), modifiers: vec!["Cmd"], text: None });
        // Sign in: clicks still count, and the recording never paused.
        w.on_input(InputEvent::Click { ts: 4, x: f64::NAN, y: f64::NAN, button: "left" });
        assert_eq!(w.state(), CaptureState::Recording);
        w.cfg.password_probe = || false;
        w.on_password_field(false);
        w.on_input(key(5, "K"));
        w.flush_keys(true);
        let events = sink.events.lock().unwrap();
        let kinds: Vec<&str> = events.iter().map(|e| e.kind.as_str()).collect();
        assert!(kinds.contains(&"click"), "{kinds:?}");
        assert!(!kinds.contains(&"shortcut"), "no shortcut from the password field: {kinds:?}");
        let typed: Vec<String> = events.iter().filter(|e| e.kind == "typed").filter_map(|e| e.payload.clone()).collect();
        assert!(typed.iter().all(|p| !p.contains('s')), "the password key is not in the text: {typed:?}");
        assert!(sink.pauses.lock().unwrap().is_empty(), "no pause");
    }
}
