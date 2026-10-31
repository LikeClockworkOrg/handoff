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
    /// A scroll, in points (about 40 per wheel notch): `dy` above zero is up (towards the top of
    /// the page), `dx` above zero is right. The pointer was at `x`, `y` (NaN when unknown).
    Scroll { ts: i64, x: f64, y: f64, dx: f64, dy: f64 },
    /// The pointer moved with the left button held: a drag, if it goes far enough.
    Drag { ts: i64, x: f64, y: f64 },
    /// The left button came up.
    Release { ts: i64, x: f64, y: f64 },
}

/// Points per wheel notch, where the platform counts notches rather than points.
#[cfg_attr(target_os = "macos", allow(dead_code))]
const NOTCH: f64 = 40.0;

#[derive(Debug, Clone, Serialize, Default)]
pub struct InputStatus {
    pub started: bool,
    /// How input is read: "event tap" (macOS), "X11 hook" or "input devices" (Linux, Wayland),
    /// "Windows hook".
    pub method: &'static str,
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
    /// The left button is down: moves are drags.
    left_down: bool,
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
            left_down: false,
        }),
        events_seen: AtomicU64::new(0),
        started: Mutex::new(false),
        error: Mutex::new(None),
    })
}

/// Whether input is being read now (a recording or the Settings check): other listeners, such as
/// the accessibility bus on Linux, drop what arrives at any other time.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn listening() -> bool {
    active()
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
    #[cfg(target_os = "linux")]
    if wayland() && active() {
        evdev_hook::start_if_needed();
    }
}

/// A Linux Wayland session, where the X11 hook sees only XWayland apps and input is read from
/// the input devices instead.
#[cfg(target_os = "linux")]
fn wayland() -> bool {
    std::env::var("XDG_SESSION_TYPE").is_ok_and(|v| v.eq_ignore_ascii_case("wayland"))
        || std::env::var("WAYLAND_DISPLAY").is_ok_and(|v| !v.is_empty())
}

fn method() -> &'static str {
    if cfg!(target_os = "macos") {
        "event tap"
    } else if cfg!(target_os = "windows") {
        "Windows hook"
    } else {
        #[cfg(target_os = "linux")]
        if wayland() {
            return "input devices";
        }
        "X11 hook"
    }
}

/// Start the global listener if it is not running yet. Safe to call repeatedly.
fn ensure_started() {
    let h = hub();
    let mut started = h.started.lock().unwrap();
    if *started {
        return;
    }
    *started = true;
    // On Wayland the input devices are read instead (evdev_hook), opened only while wanted.
    #[cfg(target_os = "linux")]
    if wayland() {
        return;
    }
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
        method: method(),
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

fn emit_drag(x: f64, y: f64) {
    publish(InputEvent::Drag { ts: crate::now_ms(), x, y });
}

fn emit_release(x: f64, y: f64) {
    publish(InputEvent::Release { ts: crate::now_ms(), x, y });
}

fn emit_scroll(x: f64, y: f64, dx: f64, dy: f64) {
    if dx == 0.0 && dy == 0.0 {
        return;
    }
    publish(InputEvent::Scroll { ts: crate::now_ms(), x, y, dx, dy });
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
    use super::{emit_click, emit_drag, emit_key, emit_release, emit_scroll, seen, Modifiers};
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
    const LEFT_UP: u32 = 2;
    const RIGHT_DOWN: u32 = 3;
    const MOUSE_MOVED: u32 = 5;
    const LEFT_DRAGGED: u32 = 6;
    const RIGHT_DRAGGED: u32 = 7;
    const KEY_DOWN: u32 = 10;
    const KEY_UP: u32 = 11;
    const FLAGS_CHANGED: u32 = 12;
    const SCROLL_WHEEL: u32 = 22;
    const OTHER_DOWN: u32 = 25;
    const OTHER_DRAGGED: u32 = 27;
    const TAP_DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
    const TAP_DISABLED_BY_USER_INPUT: u32 = 0xFFFF_FFFF;
    // CGEventField.
    const MOUSE_BUTTON_NUMBER: u32 = 3;
    const KEYBOARD_KEYCODE: u32 = 9;
    // Scroll distance in points, vertical and horizontal (kCGScrollWheelEventPointDeltaAxis1/2).
    const SCROLL_POINT_DELTA_Y: u32 = 96;
    const SCROLL_POINT_DELTA_X: u32 = 97;

    static TAP: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

    pub fn start() -> Result<(), String> {
        let mask = [
            LEFT_DOWN,
            LEFT_UP,
            RIGHT_DOWN,
            OTHER_DOWN,
            MOUSE_MOVED,
            LEFT_DRAGGED,
            RIGHT_DRAGGED,
            OTHER_DRAGGED,
            KEY_DOWN,
            KEY_UP,
            FLAGS_CHANGED,
            SCROLL_WHEEL,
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
            LEFT_DRAGGED => {
                let p = CGEventGetLocation(event);
                emit_drag(p.x, p.y);
            }
            LEFT_UP => {
                let p = CGEventGetLocation(event);
                emit_release(p.x, p.y);
            }
            SCROLL_WHEEL => {
                let p = CGEventGetLocation(event);
                let dy = CGEventGetIntegerValueField(event, SCROLL_POINT_DELTA_Y) as f64;
                // Axis 2 is positive to the left.
                let dx = -(CGEventGetIntegerValueField(event, SCROLL_POINT_DELTA_X) as f64);
                emit_scroll(p.x, p.y, dx, dy);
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
        EventType::MouseMove { x, y } => {
            st.mouse = (x, y);
            if st.left_down {
                drop(st);
                emit_drag(x, y);
            }
        }
        EventType::ButtonRelease(Button::Left) => {
            st.left_down = false;
            let (x, y) = st.mouse;
            drop(st);
            emit_release(x, y);
        }
        EventType::ButtonPress(button) => {
            if matches!(button, Button::Left) {
                st.left_down = true;
            }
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
        EventType::Wheel { delta_x, delta_y } => {
            let (x, y) = st.mouse;
            drop(st);
            // rdev counts notches, positive up and to the right.
            emit_scroll(x, y, delta_x as f64 * NOTCH, delta_y as f64 * NOTCH);
            return;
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
/// evdev key codes of the modifier keys, and which modifier each is.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn evdev_modifier(code: u16) -> Option<fn(&mut Modifiers, bool)> {
    Some(match code {
        42 | 54 => |m, on| m.shift = on,         // KEY_LEFTSHIFT, KEY_RIGHTSHIFT
        29 | 97 => |m, on| m.ctrl = on,          // KEY_LEFTCTRL, KEY_RIGHTCTRL
        56 | 100 => |m, on| m.alt = on,          // KEY_LEFTALT, KEY_RIGHTALT
        125 | 126 => |m, on| m.meta = on,        // KEY_LEFTMETA, KEY_RIGHTMETA
        _ => return None,
    })
}

/// evdev mouse button codes by name (BTN_LEFT, BTN_RIGHT, BTN_MIDDLE).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn evdev_button(code: u16) -> Option<&'static str> {
    match code {
        0x110 => Some("left"),
        0x111 => Some("right"),
        0x112 => Some("middle"),
        _ => None,
    }
}

/// An evdev key code as rdev names it: X11 key codes are evdev codes plus 8.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn evdev_key(code: u16) -> rdev::Key {
    rdev::linux_key_from_code(code as u32 + 8)
}

/// `hyprctl cursorpos` prints "x, y" in global layout coordinates.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_cursorpos(out: &str) -> Option<(f64, f64)> {
    let (x, y) = out.trim().split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

/// Linux on Wayland: read keyboards and pointers from /dev/input, which needs the user in the
/// `input` group. Devices are opened only while input is wanted (a recording or the Settings
/// check) and closed when it is not. Wayland does not give apps the pointer position: it comes
/// from the compositor where one tells (Hyprland), and is otherwise unknown, so a click is kept
/// without a marker. Characters are not available here, only keys, so typed text is not.
#[cfg(target_os = "linux")]
mod evdev_hook {
    use super::{
        active, emit_click, emit_key, emit_release, emit_scroll, evdev_button, evdev_key, evdev_modifier, hub,
        parse_cursorpos, seen,
        Modifiers, NOTCH,
    };
    use std::os::fd::AsRawFd;
    use std::sync::atomic::{AtomicBool, Ordering};

    static RUNNING: AtomicBool = AtomicBool::new(false);

    pub const NO_ACCESS: &str = "Handoff cannot read the keyboard and mouse: on Wayland it reads them from /dev/input, \
        which needs your user in the input group. Run: sudo usermod -aG input $USER, then log out and back in.";

    fn open() -> Vec<evdev::Device> {
        evdev::enumerate()
            .map(|(_, d)| d)
            .filter(|d| {
                d.supported_keys()
                    .is_some_and(|k| k.contains(evdev::Key::KEY_A) || k.contains(evdev::Key::BTN_LEFT))
            })
            .collect()
    }

    fn cursor() -> (f64, f64) {
        if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
            if let Ok(out) = std::process::Command::new("hyprctl").arg("cursorpos").output() {
                if let Some(p) = parse_cursorpos(&String::from_utf8_lossy(&out.stdout)) {
                    return p;
                }
            }
        }
        (f64::NAN, f64::NAN)
    }

    pub fn start_if_needed() {
        if RUNNING.swap(true, Ordering::SeqCst) {
            return;
        }
        std::thread::Builder::new()
            .name("handoff-evdev".into())
            .spawn(run)
            .expect("spawn input thread");
    }

    fn run() {
        let mut devices = open();
        if devices.is_empty() {
            *hub().error.lock().unwrap() = Some(NO_ACCESS.into());
            RUNNING.store(false, Ordering::SeqCst);
            return;
        }
        *hub().error.lock().unwrap() = None;
        tracing::info!(devices = devices.len(), "reading input devices");
        let mut mods = Modifiers::default();
        while active() {
            let mut fds: Vec<libc::pollfd> = devices
                .iter()
                .map(|d| libc::pollfd { fd: d.as_raw_fd(), events: libc::POLLIN, revents: 0 })
                .collect();
            let n = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, 250) };
            if n <= 0 {
                continue;
            }
            for (dev, fd) in devices.iter_mut().zip(&fds) {
                if fd.revents & libc::POLLIN == 0 {
                    continue;
                }
                let Ok(events) = dev.fetch_events() else { continue };
                for ev in events {
                    // REL_WHEEL (8) and REL_HWHEEL (6), in notches, positive up and to the right.
                    if ev.event_type() == evdev::EventType::RELATIVE && matches!(ev.code(), 6 | 8) {
                        if seen() {
                            let n = ev.value() as f64 * NOTCH;
                            let (x, y) = cursor();
                            if ev.code() == 8 {
                                emit_scroll(x, y, 0.0, n);
                            } else {
                                emit_scroll(x, y, n, 0.0);
                            }
                        }
                        continue;
                    }
                    if ev.event_type() != evdev::EventType::KEY || !seen() {
                        continue;
                    }
                    let (code, value) = (ev.code(), ev.value());
                    if let Some(set) = evdev_modifier(code) {
                        set(&mut mods, value != 0);
                    } else if value == 0 && code == 0x110 {
                        // BTN_LEFT up. Wayland gives no pointer moves, so no drags are seen here.
                        let (x, y) = cursor();
                        emit_release(x, y);
                    } else if value == 1 {
                        if let Some(button) = evdev_button(code) {
                            let (x, y) = cursor();
                            emit_click(button, x, y);
                        } else {
                            emit_key(evdev_key(code), &mods, None);
                        }
                    }
                }
            }
        }
        drop(devices); // closed until input is wanted again
        RUNNING.store(false, Ordering::SeqCst);
        // Wanted again just as this stopped: start over.
        if active() {
            start_if_needed();
        }
    }
}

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
    fn evdev_codes_read_like_the_other_hooks() {
        assert_eq!(key_name(evdev_key(30)), "A"); // KEY_A
        assert_eq!(key_name(evdev_key(31)), "S"); // KEY_S
        assert_eq!(key_name(evdev_key(28)), "Return"); // KEY_ENTER
        assert_eq!(key_name(evdev_key(2)), "1"); // KEY_1
        assert_eq!(evdev_button(0x110), Some("left"));
        assert_eq!(evdev_button(30), None);
        let mut m = Modifiers::default();
        evdev_modifier(29).unwrap()(&mut m, true); // left Ctrl down
        evdev_modifier(42).unwrap()(&mut m, true); // left Shift down
        assert_eq!(m.held(), ["Ctrl", "Shift"]);
        evdev_modifier(29).unwrap()(&mut m, false);
        assert_eq!(m.held(), ["Shift"]);
        assert!(evdev_modifier(30).is_none());
        assert_eq!(parse_cursorpos("1280, 720\n"), Some((1280.0, 720.0)));
        assert_eq!(parse_cursorpos("nonsense"), None);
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
