//! What was clicked: the control under the pointer as the platform's accessibility API names
//! it, for example `button "Download remittance"`. Exact where OCR guesses, and it survives a
//! different screen size, so the guide and the agent playbook can name controls rather than
//! coordinates.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClickTarget {
    /// Kind of control in plain words: "button", "link", "text field", "menu item".
    pub role: String,
    /// Its visible name. Never the contents of a text field.
    pub label: String,
}

impl ClickTarget {
    /// `button "Download remittance"`.
    pub fn describe(&self) -> String {
        if self.label.is_empty() {
            self.role.clone()
        } else {
            format!("{} \"{}\"", self.role, self.label)
        }
    }
}

/// Roles whose value is what the person typed: their value is never read, only their label.
const EDITABLE_ROLES: &[&str] = &["AXTextField", "AXTextArea", "AXSecureTextField", "AXComboBox", "AXSearchField"];

/// Pick the label from the attributes of an element and, failing that, its parents': the
/// title, then the description, then (except for editable fields) the value, then placeholder.
pub fn choose_label(role: &str, title: Option<&str>, description: Option<&str>, value: Option<&str>, placeholder: Option<&str>) -> String {
    let editable = EDITABLE_ROLES.contains(&role);
    [title, description, if editable { None } else { value }, placeholder]
        .into_iter()
        .flatten()
        .map(|s| s.trim())
        .find(|s| !s.is_empty())
        .map(|s| s.chars().take(80).collect::<String>())
        .unwrap_or_default()
}

/// `AXButton` -> `button`, `AXMenuItem` -> `menu item`, `AXStaticText` -> `text`.
pub fn plain_role(role: &str) -> String {
    let r = role.strip_prefix("AX").unwrap_or(role);
    match r {
        "StaticText" => "text".into(),
        "Link" => "link".into(),
        _ => {
            let mut out = String::new();
            for (i, ch) in r.chars().enumerate() {
                if ch.is_uppercase() && i > 0 {
                    out.push(' ');
                }
                out.extend(ch.to_lowercase());
            }
            out
        }
    }
}

/// The control under a point, in the OS's global coordinates.
#[cfg(target_os = "macos")]
pub fn target_at(x: f64, y: f64) -> Option<ClickTarget> {
    mac::target_at(x, y)
}

#[cfg(target_os = "windows")]
pub fn target_at(x: f64, y: f64) -> Option<ClickTarget> {
    windows::target_at(x, y)
}

#[cfg(target_os = "linux")]
pub fn target_at(x: f64, y: f64) -> Option<ClickTarget> {
    linux::target_at(x, y)
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub fn target_at(_x: f64, _y: f64) -> Option<ClickTarget> {
    None
}

/// Whether the control with the keyboard focus, in any app, is a password field. Reads only
/// the control's role, never its value.
#[cfg(target_os = "macos")]
pub fn password_field_focused() -> bool {
    mac::focused_is_secure()
}

#[cfg(target_os = "windows")]
pub fn password_field_focused() -> bool {
    windows::focused_is_password()
}

#[cfg(target_os = "linux")]
pub fn password_field_focused() -> bool {
    linux::focused_is_password()
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub fn password_field_focused() -> bool {
    false
}

/// Whether this desktop can tell a password field has the focus. Where it cannot (Linux without
/// the accessibility bus), typed text is not kept at all, so a password can never be.
#[cfg(target_os = "linux")]
pub fn password_fields_recognised() -> bool {
    linux::available()
}

#[cfg(not(target_os = "linux"))]
pub fn password_fields_recognised() -> bool {
    cfg!(any(target_os = "macos", target_os = "windows"))
}

/// Whether the point is on Handoff itself: its menu bar icon, its menu or one of its windows.
/// Such clicks are about the recording, not part of the task, and are never kept.
#[cfg(target_os = "macos")]
pub fn is_handoff_at(x: f64, y: f64) -> bool {
    mac::owner_pid_at(x, y) == Some(std::process::id() as i32)
}

#[cfg(target_os = "windows")]
pub fn is_handoff_at(x: f64, y: f64) -> bool {
    windows::owner_pid_at(x, y) == Some(std::process::id())
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn is_handoff_at(_x: f64, _y: f64) -> bool {
    false
}

/// A Windows UI Automation control type or an AT-SPI role, as the guide says it: "button",
/// "link", "text field". Both name them in CamelCase ("MenuItem", "PushButton").
pub fn plain_control(name: &str) -> String {
    match name {
        "Edit" | "Text" | "Entry" | "PasswordText" | "Document" => "text field".into(),
        "Hyperlink" | "Link" => "link".into(),
        "PushButton" | "ToggleButton" | "SplitButton" => "button".into(),
        "Label" | "Static" => "text".into(),
        _ => plain_role(name),
    }
}

/// Roles with what the person typed in them: only their name is read, never their value.
#[cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
fn editable(control: &str) -> bool {
    matches!(control, "Edit" | "Entry" | "Text" | "PasswordText" | "ComboBox" | "Document")
}

#[cfg(target_os = "windows")]
mod windows {
    use super::{choose_label, editable, plain_control, ClickTarget};
    use uiautomation::types::Point;
    use uiautomation::UIAutomation;

    thread_local! {
        // One client per thread: creating one sets the thread up for COM.
        static UIA: Option<UIAutomation> = UIAutomation::new().ok();
    }

    fn with<T>(f: impl FnOnce(&UIAutomation) -> Option<T>) -> Option<T> {
        UIA.with(|u| u.as_ref().and_then(f))
    }

    pub fn target_at(x: f64, y: f64) -> Option<ClickTarget> {
        with(|uia| {
            let el = uia.element_from_point(Point::new(x.round() as i32, y.round() as i32)).ok()?;
            let control = format!("{:?}", el.get_control_type().ok()?);
            let name = el.get_name().ok();
            let help = el.get_help_text().ok();
            // An edit's name is its label; its value (what was typed) is never read.
            let label = choose_label(if editable(&control) { "AXTextField" } else { "" }, name.as_deref(), help.as_deref(), None, None);
            Some(ClickTarget { role: plain_control(&control), label })
        })
    }

    pub fn focused_is_password() -> bool {
        with(|uia| uia.get_focused_element().ok()?.is_password().ok()).unwrap_or(false)
    }

    pub fn owner_pid_at(x: f64, y: f64) -> Option<u32> {
        with(|uia| uia.element_from_point(Point::new(x.round() as i32, y.round() as i32)).ok()?.get_process_id().ok())
    }
}

/// Linux: the accessibility bus (AT-SPI). Nothing on it says which control has the focus, so a
/// listener follows focus changes, from the first recording on, and keeps whether the focused
/// control is a password field. Events that arrive when nothing is being recorded are dropped
/// unread, as input is. Where the bus is missing, `available` is false and typed text is not kept.
#[cfg(target_os = "linux")]
mod linux {
    use super::{plain_control, ClickTarget};
    use atspi::proxy::accessible::AccessibleProxy;
    use atspi::{zbus, AccessibilityConnection, Event, ObjectEvents, Role, State};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, Once, OnceLock};

    static START: Once = Once::new();
    static AVAILABLE: AtomicBool = AtomicBool::new(false);
    static PASSWORD: AtomicBool = AtomicBool::new(false);
    // The bus connection, and the focused control's app (its bus name), for click targets.
    static CONN: OnceLock<zbus::Connection> = OnceLock::new();
    static FOCUSED_APP: Mutex<Option<String>> = Mutex::new(None);

    fn start() {
        START.call_once(|| {
            let _ = std::thread::Builder::new().name("handoff-atspi".into()).spawn(|| {
                if let Err(e) = zbus::block_on(listen()) {
                    tracing::warn!(error = %e, "accessibility bus not available: password fields cannot be recognised");
                }
                AVAILABLE.store(false, Ordering::SeqCst);
            });
            // Give the connection a moment, so the first recording's first keys are covered.
            for _ in 0..20 {
                if AVAILABLE.load(Ordering::SeqCst) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        });
    }

    async fn accessible(conn: &zbus::Connection, name: &str, path: &str) -> Option<AccessibleProxy<'static>> {
        AccessibleProxy::builder(conn)
            .destination(name.to_string())
            .ok()?
            .path(path.to_string())
            .ok()?
            .build()
            .await
            .ok()
    }

    async fn listen() -> atspi::AtspiResult<()> {
        use futures_lite::StreamExt;
        // Toolkits expose their controls only when someone asks: GNOME does by default, KDE and
        // others when a screen reader or a tool like this one asks.
        let _ = atspi::connection::set_session_accessibility(true).await;
        let a11y = AccessibilityConnection::new().await?;
        a11y.register_event::<atspi::events::object::StateChangedEvent>().await?;
        let conn = a11y.connection().clone();
        let _ = CONN.set(conn.clone());
        AVAILABLE.store(true, Ordering::SeqCst);
        tracing::info!("accessibility bus connected: password fields are recognised");
        let mut events = std::pin::pin!(a11y.event_stream());
        while let Some(ev) = events.next().await {
            let Ok(Event::Object(ObjectEvents::StateChanged(e))) = ev else { continue };
            if e.state != State::Focused || !e.enabled || !crate::input::listening() {
                continue;
            }
            let (Some(name), path) = (e.item.name_as_str(), e.item.path_as_str()) else { continue };
            let role = match accessible(&conn, name, path).await {
                Some(acc) => acc.get_role().await.unwrap_or(Role::Invalid),
                None => Role::Invalid,
            };
            PASSWORD.store(role == Role::PasswordText, Ordering::SeqCst);
            *FOCUSED_APP.lock().unwrap() = Some(name.to_string());
        }
        Ok(())
    }

    pub fn available() -> bool {
        start();
        AVAILABLE.load(Ordering::SeqCst)
    }

    pub fn focused_is_password() -> bool {
        start();
        PASSWORD.load(Ordering::SeqCst)
    }

    /// The control under a point, asked of the app that has the focus: its active window, then
    /// down to the deepest control there. Only where the toolkit answers in screen coordinates
    /// (X11); on Wayland most do not, and the click keeps only its position, as before.
    pub fn target_at(x: f64, y: f64) -> Option<ClickTarget> {
        use atspi::proxy::component::ComponentProxy;
        use atspi::CoordType;
        let conn = CONN.get()?.clone();
        let app = FOCUSED_APP.lock().unwrap().clone()?;
        let (x, y) = (x.round() as i32, y.round() as i32);
        zbus::block_on(async move {
            let root = accessible(&conn, &app, "/org/a11y/atspi/accessible/root").await?;
            // The app's active window.
            let mut at: Option<(String, String)> = None;
            for w in root.get_children().await.ok()? {
                let (Some(n), p) = (w.name_as_str(), w.path_as_str()) else { continue };
                if let Some(acc) = accessible(&conn, n, p).await {
                    if acc.get_state().await.is_ok_and(|s| s.contains(State::Active)) {
                        at = Some((n.to_string(), p.to_string()));
                        break;
                    }
                }
            }
            let (mut name, mut path) = at?;
            for _ in 0..16 {
                let comp = ComponentProxy::builder(&conn).destination(name.clone()).ok()?.path(path.clone()).ok()?.build().await.ok()?;
                let hit = comp.get_accessible_at_point(x, y, CoordType::Screen).await.ok()?;
                match (hit.name_as_str(), hit.path_as_str()) {
                    (Some(n), p) if !(n == name && p == path) && p != "/org/a11y/atspi/null" => {
                        name = n.to_string();
                        path = p.to_string();
                    }
                    _ => break,
                }
            }
            let acc = accessible(&conn, &name, &path).await?;
            let role = format!("{:?}", acc.get_role().await.ok()?);
            // The control's name only: never the text in it.
            let label = acc.name().await.ok().map(|n| n.trim().chars().take(80).collect()).unwrap_or_default();
            Some(ClickTarget { role: plain_control(&role), label })
        })
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::{choose_label, plain_role, ClickTarget};
    use std::ffi::{c_void, CStr, CString};

    type AXUIElementRef = *mut c_void;
    type CFTypeRef = *const c_void;
    type CFStringRef = *const c_void;

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXUIElementCreateSystemWide() -> AXUIElementRef;
        fn AXUIElementSetMessagingTimeout(element: AXUIElementRef, seconds: f32) -> i32;
        fn AXUIElementCopyElementAtPosition(app: AXUIElementRef, x: f32, y: f32, element: *mut AXUIElementRef) -> i32;
        fn AXUIElementCopyAttributeValue(element: AXUIElementRef, attribute: CFStringRef, value: *mut CFTypeRef) -> i32;
        fn AXUIElementGetPid(element: AXUIElementRef, pid: *mut i32) -> i32;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFStringCreateWithCString(alloc: *const c_void, s: *const i8, encoding: u32) -> CFStringRef;
        fn CFStringGetCString(s: CFStringRef, buf: *mut i8, size: isize, encoding: u32) -> bool;
        fn CFGetTypeID(cf: CFTypeRef) -> usize;
        fn CFStringGetTypeID() -> usize;
        fn CFRelease(cf: CFTypeRef);
    }

    const UTF8: u32 = 0x0800_0100;

    struct Owned(CFTypeRef);
    impl Drop for Owned {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CFRelease(self.0) }
            }
        }
    }

    fn attr_raw(el: AXUIElementRef, name: &str) -> Option<Owned> {
        let cname = CString::new(name).ok()?;
        unsafe {
            let key = Owned(CFStringCreateWithCString(std::ptr::null(), cname.as_ptr(), UTF8));
            let mut value: CFTypeRef = std::ptr::null();
            let err = AXUIElementCopyAttributeValue(el, key.0, &mut value);
            (err == 0 && !value.is_null()).then(|| Owned(value))
        }
    }

    fn attr_string(el: AXUIElementRef, name: &str) -> Option<String> {
        let v = attr_raw(el, name)?;
        unsafe {
            if CFGetTypeID(v.0) != CFStringGetTypeID() {
                return None;
            }
            let mut buf = vec![0i8; 1024];
            CFStringGetCString(v.0, buf.as_mut_ptr(), buf.len() as isize, UTF8)
                .then(|| CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned())
        }
    }

    fn describe(el: AXUIElementRef) -> (String, String) {
        let role = attr_string(el, "AXRole").unwrap_or_default();
        let label = choose_label(
            &role,
            attr_string(el, "AXTitle").as_deref(),
            attr_string(el, "AXDescription").as_deref(),
            attr_string(el, "AXValue").as_deref(),
            attr_string(el, "AXPlaceholderValue").as_deref(),
        );
        (role, label)
    }

    /// Whether the system-wide focused element is a secure text field: native ones have the role
    /// AXSecureTextField, password inputs on web pages the subrole.
    pub fn focused_is_secure() -> bool {
        unsafe {
            let system = Owned(AXUIElementCreateSystemWide());
            AXUIElementSetMessagingTimeout(system.0 as AXUIElementRef, 0.1);
            let Some(focused) = attr_raw(system.0 as AXUIElementRef, "AXFocusedUIElement") else { return false };
            let el = focused.0 as AXUIElementRef;
            attr_string(el, "AXRole").as_deref() == Some("AXSecureTextField")
                || attr_string(el, "AXSubrole").as_deref() == Some("AXSecureTextField")
        }
    }

    /// The process that owns the element at a point.
    pub fn owner_pid_at(x: f64, y: f64) -> Option<i32> {
        unsafe {
            let system = Owned(AXUIElementCreateSystemWide());
            AXUIElementSetMessagingTimeout(system.0 as AXUIElementRef, 0.25);
            let mut el: AXUIElementRef = std::ptr::null_mut();
            if AXUIElementCopyElementAtPosition(system.0 as AXUIElementRef, x as f32, y as f32, &mut el) != 0 || el.is_null() {
                return None;
            }
            let el = Owned(el as CFTypeRef);
            let mut pid = 0;
            (AXUIElementGetPid(el.0 as AXUIElementRef, &mut pid) == 0).then_some(pid)
        }
    }

    pub fn target_at(x: f64, y: f64) -> Option<ClickTarget> {
        unsafe {
            let system = Owned(AXUIElementCreateSystemWide());
            // Never hold up capture for an app that does not answer.
            AXUIElementSetMessagingTimeout(system.0 as AXUIElementRef, 0.25);
            let mut el: AXUIElementRef = std::ptr::null_mut();
            if AXUIElementCopyElementAtPosition(system.0 as AXUIElementRef, x as f32, y as f32, &mut el) != 0 || el.is_null() {
                return None;
            }
            let el = Owned(el as CFTypeRef);
            let (role, mut label) = describe(el.0 as AXUIElementRef);
            if role.is_empty() {
                return None;
            }
            // Text inside a button or link names its parent: walk up two levels for a label.
            let mut parent_role = None;
            if label.is_empty() || role == "AXStaticText" || role == "AXImage" {
                let mut cur = attr_raw(el.0 as AXUIElementRef, "AXParent");
                for _ in 0..2 {
                    let Some(p) = cur else { break };
                    let (pr, pl) = describe(p.0 as AXUIElementRef);
                    if matches!(pr.as_str(), "AXButton" | "AXLink" | "AXMenuItem" | "AXCheckBox" | "AXRadioButton" | "AXPopUpButton" | "AXTab") {
                        if !pl.is_empty() {
                            label = pl;
                        }
                        parent_role = Some(pr);
                        break;
                    }
                    if label.is_empty() && !pl.is_empty() {
                        label = pl;
                    }
                    cur = attr_raw(p.0 as AXUIElementRef, "AXParent");
                }
            }
            Some(ClickTarget {
                role: plain_role(parent_role.as_deref().unwrap_or(&role)),
                label,
            })
        }
    }
}

#[cfg(test)]
mod platform_tests {
    use super::*;

    #[test]
    fn windows_and_linux_controls_read_like_mac_roles() {
        assert_eq!(plain_control("Button"), "button");
        assert_eq!(plain_control("PushButton"), "button");
        assert_eq!(plain_control("Hyperlink"), "link");
        assert_eq!(plain_control("Edit"), "text field");
        assert_eq!(plain_control("PasswordText"), "text field");
        assert_eq!(plain_control("MenuItem"), "menu item");
        assert_eq!(plain_control("CheckBox"), "check box");
        assert!(editable("Edit") && !editable("Button"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_prefer_title_and_never_read_fields() {
        assert_eq!(choose_label("AXButton", Some(" Approve "), Some("x"), None, None), "Approve");
        assert_eq!(choose_label("AXButton", Some(""), Some("Close"), None, None), "Close");
        assert_eq!(choose_label("AXStaticText", None, None, Some("Invoice 1042"), None), "Invoice 1042");
        assert_eq!(
            choose_label("AXTextField", None, None, Some("my password1"), Some("Amount")),
            "Amount",
            "a text field is named by its placeholder, never by what was typed"
        );
        assert_eq!(choose_label("AXSecureTextField", None, None, Some("secret"), None), "");
    }

    #[test]
    fn roles_read_as_words() {
        assert_eq!(plain_role("AXButton"), "button");
        assert_eq!(plain_role("AXMenuItem"), "menu item");
        assert_eq!(plain_role("AXStaticText"), "text");
        assert_eq!(plain_role("AXPopUpButton"), "pop up button");
        let t = ClickTarget { role: "button".into(), label: "Download remittance".into() };
        assert_eq!(t.describe(), "button \"Download remittance\"");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn asking_for_a_point_never_panics() {
        // Without Accessibility for the test runner this returns None; either way it returns.
        let _ = target_at(10.0, 10.0);
    }
}
