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

#[cfg(target_os = "macos")]
pub fn target_at(x: f64, y: f64) -> Option<ClickTarget> {
    mac::target_at(x, y)
}

#[cfg(not(target_os = "macos"))]
pub fn target_at(_x: f64, _y: f64) -> Option<ClickTarget> {
    None
}

/// Whether the control with the keyboard focus, in any app, is a password field. Reads only
/// the control's role, never its value.
#[cfg(target_os = "macos")]
pub fn password_field_focused() -> bool {
    mac::focused_is_secure()
}

#[cfg(not(target_os = "macos"))]
pub fn password_field_focused() -> bool {
    false
}

/// Whether the point is on Handoff itself: its menu bar icon, its menu or one of its windows.
/// Such clicks are about the recording, not part of the task, and are never kept.
#[cfg(target_os = "macos")]
pub fn is_handoff_at(x: f64, y: f64) -> bool {
    mac::owner_pid_at(x, y) == Some(std::process::id() as i32)
}

#[cfg(not(target_os = "macos"))]
pub fn is_handoff_at(_x: f64, _y: f64) -> bool {
    false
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
