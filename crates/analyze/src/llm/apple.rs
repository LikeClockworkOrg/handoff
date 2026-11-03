//! Apple's on-device language model, through the Swift bridge in `swift/AppleModel.swift`. It
//! runs on the Mac (Apple silicon, macOS 26 or later, Apple Intelligence on) with nothing to
//! download or install. Elsewhere, or when the bridge was not built, it is unavailable.

use serde::Serialize;

/// The setting value that chooses Apple's model instead of an Ollama model.
pub const APPLE_MODEL: &str = "apple-on-device";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AppleStatus {
    Available,
    /// This Mac cannot run it (not Apple silicon, or not supported).
    NotEligible,
    /// Apple Intelligence is off in System Settings.
    NotEnabled,
    /// The model is still downloading or getting ready.
    NotReady,
    /// macOS is older than 26, or this build has no bridge.
    Unsupported,
}

impl AppleStatus {
    /// What to tell the person, when it is not available.
    pub fn explain(self) -> Option<&'static str> {
        match self {
            AppleStatus::Available => None,
            AppleStatus::NotEligible => Some("This Mac cannot run Apple's on-device model."),
            AppleStatus::NotEnabled => Some("Turn on Apple Intelligence in System Settings to use Apple's on-device model."),
            AppleStatus::NotReady => Some("Apple's on-device model is still getting ready on this Mac. Try again later."),
            AppleStatus::Unsupported => Some("Apple's on-device model needs macOS 26 or later on Apple silicon."),
        }
    }
}

#[cfg(apple_model)]
mod ffi {
    use std::ffi::c_char;
    extern "C" {
        pub fn handoff_apple_model_status() -> i32;
        pub fn handoff_apple_model_respond(system: *const c_char, prompt: *const c_char, temperature: f64, out: *mut *mut c_char) -> i32;
        pub fn handoff_apple_model_free(p: *mut c_char);
    }
}

pub fn status() -> AppleStatus {
    #[cfg(apple_model)]
    {
        match unsafe { ffi::handoff_apple_model_status() } {
            0 => AppleStatus::Available,
            1 => AppleStatus::NotEligible,
            2 => AppleStatus::NotEnabled,
            3 => AppleStatus::NotReady,
            _ => AppleStatus::Unsupported,
        }
    }
    #[cfg(not(apple_model))]
    AppleStatus::Unsupported
}

/// Ask the model, blocking until it answers.
#[cfg(apple_model)]
fn respond_blocking(system: &str, prompt: &str, temperature: f32) -> anyhow::Result<String> {
    use std::ffi::{CStr, CString};
    let system = CString::new(system.replace('\0', " "))?;
    let prompt = CString::new(prompt.replace('\0', " "))?;
    let mut out: *mut std::ffi::c_char = std::ptr::null_mut();
    let code = unsafe { ffi::handoff_apple_model_respond(system.as_ptr(), prompt.as_ptr(), temperature as f64, &mut out) };
    let text = if out.is_null() {
        String::new()
    } else {
        let t = unsafe { CStr::from_ptr(out) }.to_string_lossy().into_owned();
        unsafe { ffi::handoff_apple_model_free(out) };
        t
    };
    if code == 0 {
        Ok(text)
    } else {
        anyhow::bail!("Apple's on-device model: {text}")
    }
}

/// Ask the model on its own thread, so the caller's async runtime is not held up.
pub async fn respond(system: &str, prompt: &str, temperature: f32) -> anyhow::Result<String> {
    #[cfg(apple_model)]
    {
        let (system, prompt) = (system.to_string(), prompt.to_string());
        on_thread(move || respond_blocking(&system, &prompt, temperature)).await
    }
    #[cfg(not(apple_model))]
    {
        let _ = (system, prompt, temperature);
        anyhow::bail!("{}", AppleStatus::Unsupported.explain().unwrap_or_default())
    }
}

/// Run `f` on a new thread and wait for it without blocking: a tiny one-shot future.
#[cfg_attr(not(apple_model), allow(dead_code))]
async fn on_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::{Arc, Mutex};
    use std::task::{Context, Poll, Waker};
    struct Shared<T> {
        value: Option<T>,
        waker: Option<Waker>,
    }
    struct Wait<T>(Arc<Mutex<Shared<T>>>);
    impl<T> Future for Wait<T> {
        type Output = T;
        fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
            let mut s = self.0.lock().unwrap();
            match s.value.take() {
                Some(v) => Poll::Ready(v),
                None => {
                    s.waker = Some(cx.waker().clone());
                    Poll::Pending
                }
            }
        }
    }
    let shared = Arc::new(Mutex::new(Shared { value: None, waker: None }));
    let s2 = shared.clone();
    std::thread::spawn(move || {
        let v = f();
        let mut s = s2.lock().unwrap();
        s.value = Some(v);
        if let Some(w) = s.waker.take() {
            w.wake();
        }
    });
    Wait(shared).await
}

/// The JSON object in a reply: the model may wrap it in a code fence or a sentence, and it
/// sometimes closes a list with the wrong bracket (`[{…}, {…}}` for `[{…}, {…}]}`), so a reply
/// that does not parse is mended with [`mend_brackets`] and tried again.
pub fn json_in(text: &str) -> anyhow::Result<serde_json::Value> {
    let start = text.find('{').ok_or_else(|| anyhow::anyhow!("no JSON in the reply"))?;
    let end = text.rfind('}').ok_or_else(|| anyhow::anyhow!("no JSON in the reply"))?;
    let body = &text[start..=end];
    match serde_json::from_str(body) {
        Ok(v) => Ok(v),
        Err(e) => serde_json::from_str(&mend_brackets(body)).map_err(|_| e.into()),
    }
}

/// Closing brackets put right: a closer that does not match the innermost open bracket gets the
/// missing closers before it, and any still open at the end are closed. Strings are left alone.
pub fn mend_brackets(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 4);
    let mut open: Vec<char> = Vec::new();
    let (mut in_string, mut escaped) = (false, false);
    for c in text.chars() {
        if in_string {
            out.push(c);
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '{' => open.push('}'),
            '[' => open.push(']'),
            '}' | ']' => {
                // Close what is open inside the bracket this one closes.
                if open.contains(&c) {
                    while let Some(top) = open.pop() {
                        if top == c {
                            break;
                        }
                        out.push(top);
                    }
                } else {
                    continue;
                }
            }
            _ => {}
        }
        out.push(c);
    }
    while let Some(top) = open.pop() {
        out.push(top);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_closed_with_the_wrong_bracket_is_mended() {
        // As Apple's model wrote it, twice in a row.
        let reply = r#"{"captions": [{"step": 1, "text": "Open portal"}, {"step": 2, "text": "Pay bills {now}"}}"#;
        let v = json_in(reply).unwrap();
        assert_eq!(v["captions"][1]["text"], "Pay bills {now}", "brackets inside strings are left alone");
        assert_eq!(v["captions"].as_array().unwrap().len(), 2);
        assert_eq!(mend_brackets(r#"{"a": [1, 2"#), r#"{"a": [1, 2]}"#);
        assert_eq!(mend_brackets(r#"{"a": "x]"}"#), r#"{"a": "x]"}"#);
    }

    #[test]
    fn json_is_found_in_a_wrapped_reply() {
        let v = json_in("Here you go:\n```json\n{\"title\": \"Open the portal\", \"inputs\": []}\n```").unwrap();
        assert_eq!(v["title"], "Open the portal");
        assert!(json_in("no braces").is_err());
    }

    /// Only where Apple's model is there: a real answer, as JSON.
    #[test]
    fn the_model_answers_when_available() {
        if status() != AppleStatus::Available {
            eprintln!("skipped: {:?}", status());
            return;
        }
        let reply = futures_lite_block_on(respond(
            "Reply with JSON only: {\"title\": \"...\"}. The title is one short instruction.",
            "The person clicked the button 'Approve invoice' in the Supplier Portal.",
            0.2,
        ))
        .unwrap();
        let v = json_in(&reply).unwrap();
        assert!(v["title"].as_str().is_some_and(|t| !t.is_empty()), "{reply}");
    }

    fn futures_lite_block_on<F: std::future::Future>(f: F) -> F::Output {
        use std::task::{Context, Poll, Wake, Waker};
        struct Unpark(std::thread::Thread);
        impl Wake for Unpark {
            fn wake(self: std::sync::Arc<Self>) {
                self.0.unpark();
            }
        }
        let waker = Waker::from(std::sync::Arc::new(Unpark(std::thread::current())));
        let mut cx = Context::from_waker(&waker);
        let mut f = std::pin::pin!(f);
        loop {
            if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
                return v;
            }
            std::thread::park();
        }
    }
}
