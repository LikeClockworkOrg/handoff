//! Global mouse and keyboard hook, started once per process and shared by sessions.
//!
//! `rdev::listen` blocks its thread for the life of the process and offers no stop, so the hub
//! runs it once and fans events out to whichever session is subscribed. Nothing is written to
//! disk here; the session decides what to keep.

use crossbeam_channel::{unbounded, Receiver, Sender};
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone)]
pub enum InputEvent {
    Click {
        ts: i64,
        x: f64,
        y: f64,
        button: &'static str,
    },
    /// A key press with the modifiers held at that moment. `text` is the character the OS
    /// reported, when any, and is only consumed when typed-text capture is on.
    Key {
        ts: i64,
        key: String,
        modifiers: Vec<&'static str>,
        text: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct InputStatus {
    pub started: bool,
    /// Total events observed since start; stays at zero on macOS until Accessibility and Input
    /// Monitoring are granted, which is how the permissions checklist verifies them.
    pub events_seen: u64,
    pub error: Option<String>,
}

#[derive(Default)]
struct Modifiers {
    shift: bool,
    ctrl: bool,
    alt: bool,
    meta: bool,
}

impl Modifiers {
    fn held(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        if self.meta {
            v.push(META_NAME);
        }
        if self.ctrl {
            v.push("Ctrl");
        }
        if self.alt {
            v.push(ALT_NAME);
        }
        if self.shift {
            v.push("Shift");
        }
        v
    }
}

#[cfg(target_os = "macos")]
const META_NAME: &str = "Cmd";
#[cfg(target_os = "windows")]
const META_NAME: &str = "Win";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const META_NAME: &str = "Super";

#[cfg(target_os = "macos")]
const ALT_NAME: &str = "Option";
#[cfg(not(target_os = "macos"))]
const ALT_NAME: &str = "Alt";

struct Hub {
    subscribers: Mutex<Vec<Sender<InputEvent>>>,
    state: Mutex<HubState>,
    events_seen: AtomicU64,
    started: Mutex<bool>,
    error: Mutex<Option<String>>,
}

struct HubState {
    mouse: (f64, f64),
    modifiers: Modifiers,
}

static HUB: OnceLock<Hub> = OnceLock::new();

fn hub() -> &'static Hub {
    HUB.get_or_init(|| Hub {
        subscribers: Mutex::new(Vec::new()),
        state: Mutex::new(HubState {
            mouse: (0.0, 0.0),
            modifiers: Modifiers::default(),
        }),
        events_seen: AtomicU64::new(0),
        started: Mutex::new(false),
        error: Mutex::new(None),
    })
}

/// Start the global listener thread if it is not running yet. Safe to call repeatedly.
pub fn ensure_started() {
    let h = hub();
    let mut started = h.started.lock().unwrap();
    if *started {
        return;
    }
    *started = true;
    std::thread::Builder::new()
        .name("handoff-input".into())
        .spawn(|| {
            if let Err(e) = rdev::listen(on_event) {
                let msg = format!("{e:?}");
                tracing::error!(error = %msg, "input listener failed");
                *hub().error.lock().unwrap() = Some(msg);
            }
        })
        .expect("spawn input thread");
}

/// Subscribe to input events. Drop the receiver to unsubscribe.
pub fn subscribe() -> Receiver<InputEvent> {
    ensure_started();
    let (tx, rx) = unbounded();
    hub().subscribers.lock().unwrap().push(tx);
    rx
}

pub fn status() -> InputStatus {
    let h = hub();
    InputStatus {
        started: *h.started.lock().unwrap(),
        events_seen: h.events_seen.load(Ordering::Relaxed),
        error: h.error.lock().unwrap().clone(),
    }
}

fn publish(ev: InputEvent) {
    let mut subs = hub().subscribers.lock().unwrap();
    subs.retain(|s| s.send(ev.clone()).is_ok());
}

fn on_event(event: rdev::Event) {
    use rdev::{Button, EventType, Key};
    let h = hub();
    h.events_seen.fetch_add(1, Ordering::Relaxed);
    let ts = crate::now_ms();
    let mut st = h.state.lock().unwrap();
    match event.event_type {
        EventType::MouseMove { x, y } => st.mouse = (x, y),
        EventType::ButtonPress(button) => {
            let name = match button {
                Button::Left => "left",
                Button::Right => "right",
                Button::Middle => "middle",
                _ => "other",
            };
            let (x, y) = st.mouse;
            drop(st);
            publish(InputEvent::Click {
                ts,
                x,
                y,
                button: name,
            });
        }
        EventType::KeyPress(key) => {
            match key {
                Key::ShiftLeft | Key::ShiftRight => st.modifiers.shift = true,
                Key::ControlLeft | Key::ControlRight => st.modifiers.ctrl = true,
                Key::Alt | Key::AltGr => st.modifiers.alt = true,
                Key::MetaLeft | Key::MetaRight => st.modifiers.meta = true,
                _ => {
                    let modifiers = st.modifiers.held();
                    drop(st);
                    let text = event
                        .unicode
                        .as_ref()
                        .filter(|u| !u.is_dead)
                        .and_then(|u| u.name.clone());
                    publish(InputEvent::Key {
                        ts,
                        key: key_name(key),
                        modifiers,
                        text,
                    });
                }
            }
        }
        EventType::KeyRelease(key) => match key {
            Key::ShiftLeft | Key::ShiftRight => st.modifiers.shift = false,
            Key::ControlLeft | Key::ControlRight => st.modifiers.ctrl = false,
            Key::Alt | Key::AltGr => st.modifiers.alt = false,
            Key::MetaLeft | Key::MetaRight => st.modifiers.meta = false,
            _ => {}
        },
        _ => {}
    }
}

/// Readable key name: single letters uppercase, others as rdev spells them.
pub fn key_name(key: rdev::Key) -> String {
    let s = format!("{key:?}");
    match s.strip_prefix("Key") {
        Some(rest) if rest.len() == 1 => rest.to_uppercase(),
        _ => match s.strip_prefix("Num") {
            Some(rest) if rest.len() == 1 => rest.to_string(),
            _ => s,
        },
    }
}

/// Format a shortcut like `Cmd+Shift+S`.
pub fn shortcut_label(modifiers: &[&str], key: &str) -> String {
    let mut parts: Vec<&str> = modifiers.to_vec();
    parts.push(key);
    parts.join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_names_are_readable() {
        assert_eq!(key_name(rdev::Key::KeyS), "S");
        assert_eq!(key_name(rdev::Key::Num4), "4");
        assert_eq!(key_name(rdev::Key::Return), "Return");
        assert_eq!(key_name(rdev::Key::Escape), "Escape");
    }

    #[test]
    fn shortcut_labels() {
        assert_eq!(shortcut_label(&["Ctrl", "Shift"], "S"), "Ctrl+Shift+S");
        assert_eq!(shortcut_label(&[], "Return"), "Return");
    }

    #[test]
    fn modifier_order_is_stable() {
        let m = Modifiers {
            shift: true,
            ctrl: true,
            alt: false,
            meta: true,
        };
        assert_eq!(m.held(), vec![META_NAME, "Ctrl", "Shift"]);
    }
}
