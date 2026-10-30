//! Global mouse and keyboard hook, shared by sessions.
//!
//! Handoff reads the mouse and keyboard only while it records, and for a short check when
//! Settings opens (to show the hook works). At any other time nothing is read: on macOS the
//! session-level event tap is switched off; elsewhere `rdev::listen`, which cannot be stopped
//! once started, hands each event over and it is dropped unread, uncounted. The hook is first
//! installed when a recording or a check needs it, not at launch. Nothing is written to disk
//! here; the session decides what to keep.

pub use crossbeam_channel::RecvTimeoutError;
use crossbeam_channel::{unbounded, Receiver, Sender};
use serde::Serialize;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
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

#[derive(Default, Clone)]
struct Modifiers {
    shift: bool,
    ctrl: bool,
    alt: bool,
    meta: bool,
}

impl Modifiers {
    /// Modifiers from a macOS `CGEventFlags` mask.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    fn from_cg_flags(flags: u64) -> Modifiers {
        Modifiers {
            shift: flags & 0x0002_0000 != 0,
            ctrl: flags & 0x0004_0000 != 0,
            alt: flags & 0x0008_0000 != 0,
            meta: flags & 0x0010_0000 != 0,
        }
    }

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
    subscribers: Mutex<Vec<(u64, Sender<InputEvent>)>>,
    next_id: AtomicU64,
    /// End of the current Settings check, in ms since the epoch.
    checking_until: AtomicI64,
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    state: Mutex<HubState>,
    events_seen: AtomicU64,
    started: Mutex<bool>,
    error: Mutex<Option<String>>,
}

// Tracked between events by the rdev listener; the macOS tap reads both from each event.
#[cfg_attr(target_os = "macos", allow(dead_code))]
struct HubState {
    mouse: (f64, f64),
    modifiers: Modifiers,
}

static HUB: OnceLock<Hub> = OnceLock::new();

fn hub() -> &'static Hub {
    HUB.get_or_init(|| Hub {
        subscribers: Mutex::new(Vec::new()),
        next_id: AtomicU64::new(0),
        checking_until: AtomicI64::new(0),
        state: Mutex::new(HubState {
            mouse: (0.0, 0.0),
            modifiers: Modifiers::default(),
        }),
        events_seen: AtomicU64::new(0),
        started: Mutex::new(false),
        error: Mutex::new(None),
    })
}

/// Whether anything wants input now: a recording, or a check that has not run out.
fn active() -> bool {
    let h = hub();
    !h.subscribers.lock().unwrap().is_empty() || crate::now_ms() < h.checking_until.load(Ordering::SeqCst)
}

/// Switch the macOS tap on or off to match [`active`]. Elsewhere there is nothing to switch.
fn update_listening() {
    #[cfg(target_os = "macos")]
    mac_tap::set_enabled(active());
}

/// Start the global listener if it is not running yet. Safe to call repeatedly.
fn ensure_started() {
    let h = hub();
    let mut started = h.started.lock().unwrap();
    if *started {
        return;
    }
    *started = true;
    std::thread::Builder::new()
        .name("handoff-input".into())
        .spawn(listen)
        .expect("spawn input thread");
}

/// A subscription to input events; input is read while at least one exists. Dropping it
/// unsubscribes.
pub struct Subscription {
    id: u64,
    pub rx: Receiver<InputEvent>,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        hub().subscribers.lock().unwrap().retain(|(id, _)| *id != self.id);
        update_listening();
    }
}

/// Subscribe to input events: a recording does, for as long as it runs.
pub fn subscribe() -> Subscription {
    let h = hub();
    let (tx, rx) = unbounded();
    let id = h.next_id.fetch_add(1, Ordering::SeqCst);
    h.subscribers.lock().unwrap().push((id, tx));
    ensure_started();
    update_listening();
    Subscription { id, rx }
}

/// Read input for `secs` seconds without a recording, to count events for the Settings check.
pub fn check_for(secs: u64) {
    let h = hub();
    h.checking_until.store(crate::now_ms() + secs as i64 * 1000, Ordering::SeqCst);
    ensure_started();
    update_listening();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(secs) + std::time::Duration::from_millis(50));
        update_listening();
    });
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
    let subs = hub().subscribers.lock().unwrap();
    for (_, s) in subs.iter() {
        let _ = s.send(ev.clone());
    }
}

/// Count an event for the Settings check. Returns false when nothing wants input, and the
/// event must then be dropped unread.
fn seen() -> bool {
    if !active() {
        return false;
    }
    hub().events_seen.fetch_add(1, Ordering::Relaxed);
    true
}

fn emit_click(button: &'static str, x: f64, y: f64) {
    publish(InputEvent::Click {
        ts: crate::now_ms(),
        x,
        y,
        button,
    });
}

fn emit_key(key: rdev::Key, modifiers: &Modifiers, text: Option<String>) {
    use rdev::Key;
    if matches!(
        key,
        Key::ShiftLeft
            | Key::ShiftRight
            | Key::ControlLeft
            | Key::ControlRight
            | Key::Alt
            | Key::AltGr
            | Key::MetaLeft
            | Key::MetaRight
            | Key::CapsLock
    ) {
        return;
    }
    publish(InputEvent::Key {
        ts: crate::now_ms(),
        key: key_name(key),
        modifiers: modifiers.held(),
        text: text.filter(|t| !t.is_empty() && !t.chars().any(char::is_control)),
    });
}

/// macOS: Handoff's own listen-only event tap at the login-session level.
///
/// The rdev fork taps at the HID level, where hardware input arrives. Keystrokes posted by
/// automation, accessibility and remote-control tools enter one level later, at the session, so
/// an HID tap never sees them (mouse events posted at HID still arrive, which hides the gap).
/// A session tap sees hardware and posted input alike. Each event also carries its own position
/// and modifier flags, so nothing has to be tracked between events. The tap is added to the main
/// run loop, which the app's event loop runs; creation is retried until Input Monitoring is
/// granted, so a grant takes effect without restarting.
#[cfg(target_os = "macos")]
fn listen() {
    loop {
        match mac_tap::start() {
            Ok(()) => {
                *hub().error.lock().unwrap() = None;
                tracing::info!("input tap running at session level");
                return;
            }
            Err(e) => {
                let mut err = hub().error.lock().unwrap();
                if err.is_none() {
                    tracing::warn!(error = %e, "input tap not available yet; retrying");
                }
                *err = Some(e);
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
}

#[cfg(target_os = "macos")]
mod mac_tap {
    use super::{emit_click, emit_key, seen, Modifiers};
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

    type CGEventRef = *mut c_void;
    type CFMachPortRef = *mut c_void;
    type TapCallback =
        extern "C" fn(proxy: *mut c_void, kind: u32, event: CGEventRef, user: *mut c_void) -> CGEventRef;

    #[repr(C)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventTapCreate(
            tap: u32,
            place: u32,
            options: u32,
            events_of_interest: u64,
            callback: TapCallback,
            user_info: *mut c_void,
        ) -> CFMachPortRef;
        fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);
        fn CGEventGetLocation(event: CGEventRef) -> CGPoint;
        fn CGEventGetFlags(event: CGEventRef) -> u64;
        fn CGEventGetIntegerValueField(event: CGEventRef, field: u32) -> i64;
        fn CGEventKeyboardGetUnicodeString(
            event: CGEventRef,
            max_len: usize,
            actual_len: *mut usize,
            buf: *mut u16,
        );
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFMachPortCreateRunLoopSource(alloc: *const c_void, port: CFMachPortRef, order: isize) -> *mut c_void;
        fn CFRunLoopGetMain() -> *mut c_void;
        fn CFRunLoopAddSource(rl: *mut c_void, source: *mut c_void, mode: *const c_void);
        static kCFRunLoopCommonModes: *const c_void;
    }

    // CGEventTapLocation, CGEventTapPlacement, CGEventTapOptions.
    const SESSION_TAP: u32 = 1;
    const HEAD_INSERT: u32 = 0;
    const LISTEN_ONLY: u32 = 1;
    // CGEventType.
    const LEFT_DOWN: u32 = 1;
    const RIGHT_DOWN: u32 = 3;
    const MOUSE_MOVED: u32 = 5;
    const LEFT_DRAGGED: u32 = 6;
    const RIGHT_DRAGGED: u32 = 7;
    const KEY_DOWN: u32 = 10;
    const KEY_UP: u32 = 11;
    const FLAGS_CHANGED: u32 = 12;
    const OTHER_DOWN: u32 = 25;
    const OTHER_DRAGGED: u32 = 27;
    const TAP_DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
    const TAP_DISABLED_BY_USER_INPUT: u32 = 0xFFFF_FFFF;
    // CGEventField.
    const MOUSE_BUTTON_NUMBER: u32 = 3;
    const KEYBOARD_KEYCODE: u32 = 9;

    static TAP: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

    pub fn start() -> Result<(), String> {
        let mask = [
            LEFT_DOWN,
            RIGHT_DOWN,
            OTHER_DOWN,
            MOUSE_MOVED,
            LEFT_DRAGGED,
            RIGHT_DRAGGED,
            OTHER_DRAGGED,
            KEY_DOWN,
            KEY_UP,
            FLAGS_CHANGED,
        ]
        .iter()
        .fold(0u64, |m, t| m | (1 << t));
        unsafe {
            let tap = CGEventTapCreate(SESSION_TAP, HEAD_INSERT, LISTEN_ONLY, mask, callback, std::ptr::null_mut());
            if tap.is_null() {
                return Err("macOS refused the input listener: grant Input Monitoring to Handoff".into());
            }
            let source = CFMachPortCreateRunLoopSource(std::ptr::null(), tap, 0);
            if source.is_null() {
                return Err("could not attach the input listener to the run loop".into());
            }
            TAP.store(tap, Ordering::SeqCst);
            CFRunLoopAddSource(CFRunLoopGetMain(), source, kCFRunLoopCommonModes);
            ENABLED.store(super::active(), Ordering::SeqCst);
            CGEventTapEnable(tap, super::active());
        }
        Ok(())
    }

    /// Off: macOS delivers no events to Handoff at all.
    /// Whether the tap is switched on, as Handoff last asked.
    static ENABLED: AtomicBool = AtomicBool::new(false);

    /// Off: macOS delivers no events to Handoff at all. Only calls into the system when the state
    /// changes.
    pub fn set_enabled(on: bool) {
        let tap = TAP.load(Ordering::SeqCst);
        if !tap.is_null() && ENABLED.swap(on, Ordering::SeqCst) != on {
            unsafe { CGEventTapEnable(tap, on) };
        }
    }

    extern "C" fn callback(_proxy: *mut c_void, kind: u32, event: CGEventRef, _user: *mut c_void) -> CGEventRef {
        // Never unwind into CoreGraphics.
        let _ = std::panic::catch_unwind(|| unsafe { handle(kind, event) });
        event
    }

    unsafe fn handle(kind: u32, event: CGEventRef) {
        match kind {
            TAP_DISABLED_BY_TIMEOUT => {
                // macOS switched the tap off after a slow callback: back on, if input is wanted.
                // (Not on TAP_DISABLED_BY_USER_INPUT: that is the notice of Handoff's own switch
                // off, and answering it with another switch made the two call each other forever.)
                if super::active() {
                    ENABLED.store(false, Ordering::SeqCst);
                    set_enabled(true);
                }
            }
            TAP_DISABLED_BY_USER_INPUT => {}
            _ if !seen() => {}
            LEFT_DOWN | RIGHT_DOWN | OTHER_DOWN => {
                let p = CGEventGetLocation(event);
                let button = match kind {
                    LEFT_DOWN => "left",
                    RIGHT_DOWN => "right",
                    _ if CGEventGetIntegerValueField(event, MOUSE_BUTTON_NUMBER) == 2 => "middle",
                    _ => "other",
                };
                emit_click(button, p.x, p.y);
            }
            KEY_DOWN => {
                let code = CGEventGetIntegerValueField(event, KEYBOARD_KEYCODE);
                let modifiers = Modifiers::from_cg_flags(CGEventGetFlags(event));
                let mut buf = [0u16; 8];
                let mut len = 0usize;
                CGEventKeyboardGetUnicodeString(event, buf.len(), &mut len, buf.as_mut_ptr());
                let text = (len > 0).then(|| String::from_utf16_lossy(&buf[..len.min(buf.len())]));
                emit_key(rdev::key_from_code(code as _), &modifiers, text);
            }
            _ => {}
        }
    }
}

/// Elsewhere: rdev's global hook, with modifiers tracked from key presses and releases and the
/// click position from the last pointer move.
#[cfg(not(target_os = "macos"))]
fn listen() {
    if let Err(e) = rdev::listen(on_event) {
        let msg = format!("{e:?}");
        tracing::error!(error = %msg, "input listener failed");
        *hub().error.lock().unwrap() = Some(msg);
    }
}

#[cfg(not(target_os = "macos"))]
fn on_event(event: rdev::Event) {
    use rdev::{Button, EventType, Key};
    if !seen() {
        // Not recording: dropped unread. Modifiers start afresh next time.
        hub().state.lock().unwrap().modifiers = Modifiers::default();
        return;
    }
    let mut st = hub().state.lock().unwrap();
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
            emit_click(name, x, y);
        }
        EventType::KeyPress(key) => match key {
            Key::ShiftLeft | Key::ShiftRight => st.modifiers.shift = true,
            Key::ControlLeft | Key::ControlRight => st.modifiers.ctrl = true,
            Key::Alt | Key::AltGr => st.modifiers.alt = true,
            Key::MetaLeft | Key::MetaRight => st.modifiers.meta = true,
            _ => {
                let modifiers = st.modifiers.clone();
                drop(st);
                let text = event.unicode.filter(|u| !u.is_dead).and_then(|u| u.name);
                emit_key(key, &modifiers, text);
            }
        },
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
    fn input_is_read_only_while_recording_or_checking() {
        assert!(!active(), "nothing is read at start");
        assert!(!seen(), "an event outside a recording is dropped uncounted");
        let before = status().events_seen;
        let sub = subscribe();
        assert!(active());
        assert!(seen());
        drop(sub);
        assert!(!active(), "the recording ended");
        assert!(!seen());
        assert_eq!(status().events_seen, before + 1);
        check_for(1);
        assert!(active(), "the Settings check reads for a while");
        hub().checking_until.store(0, Ordering::SeqCst);
        assert!(!active());
    }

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

    #[test]
    fn cg_flags_map_to_modifiers() {
        // kCGEventFlagMaskCommand | kCGEventFlagMaskShift, plus a non-modifier bit.
        let m = Modifiers::from_cg_flags(0x0010_0000 | 0x0002_0000 | 0x100);
        assert_eq!(m.held(), vec![META_NAME, "Shift"]);
        assert!(Modifiers::from_cg_flags(0).held().is_empty());
    }
}
