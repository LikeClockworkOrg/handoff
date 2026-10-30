//! Splits a run's frames and events into steps without any model: boundaries at window
//! changes, long idle gaps, and clicks that come after a quiet spell.

use handoff_store::{Event, Frame, FrameTrigger};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Click {
    pub ts: i64,
    pub x: i32,
    pub y: i32,
    pub button: String,
    /// The control clicked, as the accessibility API named it: `button "Download remittance"`.
    #[serde(default)]
    pub target: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Segment {
    pub start: i64,
    pub end: i64,
    pub app: String,
    pub title: String,
    pub clicks: Vec<Click>,
    pub shortcuts: Vec<String>,
    /// Scrolls, as their direction ("down"), in order.
    pub scrolls: Vec<String>,
    pub key_count: u32,
    /// Typed text bursts, only present when typed-text capture was on.
    pub typed: Vec<String>,
    pub frame_ids: Vec<i64>,
    /// Frame that best shows this step: the click frame nearest the midpoint, else the first.
    pub representative: Option<i64>,
}

impl Segment {
    pub fn duration_ms(&self) -> i64 {
        (self.end - self.start).max(0)
    }
}

#[derive(Debug, Clone)]
pub struct SegmentConfig {
    /// Quiet time that starts a new step.
    pub idle_ms: i64,
    /// A click this long after the previous click starts a new step.
    pub click_gap_ms: i64,
    /// Steps shorter than this with no clicks are merged into a neighbour.
    pub min_ms: i64,
}

impl Default for SegmentConfig {
    fn default() -> Self {
        SegmentConfig {
            idle_ms: 20_000,
            click_gap_ms: 8_000,
            min_ms: 3_000,
        }
    }
}

enum Item<'a> {
    Event(&'a Event),
    Frame(&'a Frame),
}

impl Item<'_> {
    fn ts(&self) -> i64 {
        match self {
            Item::Event(e) => e.ts,
            Item::Frame(f) => f.ts,
        }
    }

    fn app_title(&self) -> (&str, &str) {
        match self {
            Item::Event(e) => (&e.app, &e.window_title),
            Item::Frame(f) => (&f.app, &f.window_title),
        }
    }
}

fn payload_count(e: &Event) -> u32 {
    e.payload
        .as_deref()
        .and_then(|p| serde_json::from_str::<serde_json::Value>(p).ok())
        .and_then(|v| v["count"].as_u64())
        .unwrap_or(0) as u32
}

fn payload_text(e: &Event) -> Option<String> {
    e.payload
        .as_deref()
        .and_then(|p| serde_json::from_str::<serde_json::Value>(p).ok())
        .and_then(|v| v["text"].as_str().map(str::to_string))
        .filter(|t| !t.trim().is_empty())
}

/// Segment a run. `run_end` closes the last step.
pub fn segment(frames: &[Frame], events: &[Event], run_end: i64, cfg: &SegmentConfig) -> Vec<Segment> {
    let mut items: Vec<Item> = events
        .iter()
        .map(Item::Event)
        .chain(frames.iter().map(Item::Frame))
        .collect();
    items.sort_by_key(|i| i.ts());

    let mut out: Vec<Segment> = Vec::new();
    let mut cur: Option<Segment> = None;
    let mut last_ts: Option<i64> = None;
    let mut last_click: Option<i64> = None;

    for item in items {
        let t = item.ts();
        let (app, title) = item.app_title();
        let is_click = matches!(item, Item::Event(e) if e.kind == "click");
        let is_window = matches!(item, Item::Event(e) if e.kind == "window_change");

        let boundary = match &cur {
            None => true,
            Some(c) => {
                let window_changed = is_window && (c.app != app || c.title != title);
                let idle = last_ts.map(|l| t - l > cfg.idle_ms).unwrap_or(false);
                let click_gap = is_click && last_click.map(|l| t - l > cfg.click_gap_ms).unwrap_or(false);
                window_changed || idle || click_gap
            }
        };
        if boundary {
            if let Some(mut c) = cur.take() {
                c.end = t;
                out.push(c);
            }
            cur = Some(Segment {
                start: t,
                end: t,
                app: app.to_string(),
                title: title.to_string(),
                ..Default::default()
            });
            last_click = None;
        }
        let c = cur.as_mut().expect("segment open");
        match item {
            Item::Event(e) => match e.kind.as_str() {
                "click" => {
                    c.clicks.push(Click {
                        ts: e.ts,
                        x: e.x.unwrap_or(0),
                        y: e.y.unwrap_or(0),
                        button: e.button.clone().unwrap_or_default(),
                        target: click_target(e),
                    });
                    last_click = Some(t);
                }
                "shortcut" => {
                    if let Some(k) = &e.keys {
                        c.shortcuts.push(k.clone());
                    }
                }
                "scroll" => {
                    let dir = e
                        .payload
                        .as_deref()
                        .and_then(|p| serde_json::from_str::<serde_json::Value>(p).ok())
                        .and_then(|v| v.get("direction")?.as_str().map(String::from));
                    if let Some(d) = dir {
                        c.scrolls.push(d);
                    }
                }
                "keycount" | "typed" => {
                    c.key_count += payload_count(e);
                    if let Some(text) = payload_text(e) {
                        c.typed.push(text);
                    }
                }
                _ => {}
            },
            Item::Frame(f) => c.frame_ids.push(f.id),
        }
        last_ts = Some(t);
    }
    if let Some(mut c) = cur.take() {
        c.end = run_end.max(c.start);
        out.push(c);
    }

    merge_short(&mut out, cfg.min_ms);
    pick_representatives(&mut out, frames);
    out
}

fn absorb(into: &mut Segment, seg: Segment, before: bool) {
    if before {
        into.start = seg.start;
        let mut frames = seg.frame_ids;
        frames.extend(into.frame_ids.drain(..));
        into.frame_ids = frames;
        let mut shortcuts = seg.shortcuts;
        shortcuts.extend(into.shortcuts.drain(..));
        into.shortcuts = shortcuts;
        let mut typed = seg.typed;
        typed.extend(into.typed.drain(..));
        into.typed = typed;
        let mut scrolls = seg.scrolls;
        scrolls.extend(into.scrolls.drain(..));
        into.scrolls = scrolls;
        let mut clicks = seg.clicks;
        clicks.extend(into.clicks.drain(..));
        into.clicks = clicks;
    } else {
        into.end = seg.end;
        into.frame_ids.extend(seg.frame_ids);
        into.shortcuts.extend(seg.shortcuts);
        into.typed.extend(seg.typed);
        into.scrolls.extend(seg.scrolls);
        into.clicks.extend(seg.clicks);
    }
    into.key_count += seg.key_count;
    if into.app.is_empty() {
        into.app = seg.app;
        into.title = seg.title;
    }
}

/// Fold short steps without clicks (a glance at another tab, a moment between windows) into a
/// neighbour. A neighbour in the same app is preferred, the previous one first. A glance with
/// keys or shortcuts never crosses apps (they would be credited to the wrong app) and stays a
/// step of its own; a pure glance joins the next step, or the previous one at the end,
/// contributing only its time, since its screenshots show another app.
fn merge_short(segs: &mut Vec<Segment>, min_ms: i64) {
    let mut i = 0;
    while i < segs.len() && segs.len() > 1 {
        let short = segs[i].duration_ms() < min_ms && segs[i].clicks.is_empty();
        let pure = segs[i].shortcuts.is_empty() && segs[i].key_count == 0 && segs[i].typed.is_empty();
        let same = |j: usize| segs.get(j).is_some_and(|s| s.app == segs[i].app);
        let target = if !short {
            None
        } else if i > 0 && same(i - 1) {
            Some(i - 1)
        } else if same(i + 1) {
            Some(i + 1)
        } else if pure && i + 1 < segs.len() {
            Some(i + 1)
        } else if pure && i > 0 {
            Some(i - 1)
        } else {
            None
        };
        match target {
            Some(t) => {
                let mut seg = segs.remove(i);
                let other_app = seg.app != segs[if t < i { t } else { i }].app;
                if other_app {
                    seg.frame_ids.clear();
                }
                if t < i {
                    absorb(&mut segs[t], seg, false);
                } else {
                    absorb(&mut segs[i], seg, true);
                }
                // Look at the merged neighbour again: it may still be short.
                i = i.saturating_sub(1);
            }
            None => i += 1,
        }
    }
}

fn pick_representatives(segs: &mut [Segment], frames: &[Frame]) {
    let by_id: HashMap<i64, &Frame> = frames.iter().map(|f| (f.id, f)).collect();
    for s in segs.iter_mut() {
        let mid = (s.start + s.end) / 2;
        let click_frame = s
            .frame_ids
            .iter()
            .filter_map(|id| by_id.get(id))
            .filter(|f| f.trigger == FrameTrigger::Click)
            .min_by_key(|f| (f.ts - mid).abs())
            .map(|f| f.id);
        s.representative = click_frame.or_else(|| s.frame_ids.first().copied());
    }
}

/// Without a model's view, a step looks like a detour when its window shows up nowhere else in
/// the run, it is brief, and nothing in its app or window title echoes the task's name.
pub fn looks_like_detour(seg: &Segment, all: &[Segment], task: &str) -> bool {
    let elsewhere = all
        .iter()
        .filter(|s| !std::ptr::eq(*s, seg))
        .any(|s| s.app == seg.app && s.title == seg.title);
    let words = |t: &str| -> Vec<String> {
        t.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.len() >= 4)
            .map(str::to_string)
            .collect()
    };
    let task_words = words(task);
    let related = words(&format!("{} {}", seg.app, seg.title))
        .iter()
        .any(|w| task_words.iter().any(|t| t.starts_with(w.as_str()) || w.starts_with(t.as_str())));
    !elsewhere && !related && seg.duration_ms() < 20_000
}

/// `button "Download remittance"` from a click event's payload, when capture named the control.
pub fn click_target(e: &Event) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(e.payload.as_deref()?).ok()?;
    let role = v["target"]["role"].as_str()?.trim();
    let label = v["target"]["label"].as_str().unwrap_or("").trim();
    match (role.is_empty(), label.is_empty()) {
        (true, _) => None,
        (false, true) => Some(role.to_string()),
        (false, false) => Some(format!("{role} \"{label}\"")),
    }
}

/// Plain wording used when no model is available (or as the starting point for one).
pub fn template_description(seg: &Segment) -> (String, String) {
    let title = match (seg.app.is_empty(), seg.title.is_empty()) {
        (false, false) => format!("Work in {}: {}", seg.app, truncate(&seg.title, 48)),
        (false, true) => format!("Work in {}", seg.app),
        _ => "Work on screen".to_string(),
    };
    let mut parts = Vec::new();
    match seg.clicks.len() {
        0 => {}
        1 => parts.push("1 click".to_string()),
        n => parts.push(format!("{n} clicks")),
    }
    if !seg.shortcuts.is_empty() {
        parts.push(format!("shortcuts {}", seg.shortcuts.join(", ")));
    }
    if seg.key_count > 0 {
        parts.push(format!("{} keys typed", seg.key_count));
    }
    let detail = if parts.is_empty() {
        "Looked at the screen.".to_string()
    } else {
        let mut d = parts.join(", ");
        d.push('.');
        d[..1].to_uppercase() + &d[1..]
    };
    (title, detail)
}

pub fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let cut: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{}…", cut.trim_end())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(ts: i64, kind: &str, app: &str, title: &str) -> Event {
        Event {
            id: ts,
            run_id: 1,
            ts,
            kind: kind.into(),
            x: Some(10),
            y: Some(20),
            button: Some("left".into()),
            keys: if kind == "shortcut" { Some("Cmd+S".into()) } else { None },
            app: app.into(),
            window_title: title.into(),
            payload: if kind == "keycount" { Some(r#"{"count":5}"#.into()) } else { None },
        }
    }

    #[test]
    fn brief_unrelated_one_offs_look_like_detours() {
        let seg = |start: i64, end: i64, app: &str, title: &str| Segment {
            start,
            end,
            app: app.into(),
            title: title.into(),
            ..Default::default()
        };
        let all = vec![
            seg(0, 30_000, "Safari", "Supplier Portal - Invoices"),
            seg(30_000, 40_000, "Safari", "Weather - London"),
            seg(40_000, 50_000, "TextEdit", "supplier-invoices.txt"),
            seg(50_000, 90_000, "Calculator", "Calculator"),
            seg(90_000, 95_000, "Safari", "Supplier Portal - Invoices"),
        ];
        let task = "Monthly supplier invoices";
        assert!(looks_like_detour(&all[1], &all, task), "weather: brief, one-off, unrelated");
        assert!(!looks_like_detour(&all[2], &all, task), "title echoes the task");
        assert!(!looks_like_detour(&all[3], &all, task), "too long to be a glance");
        assert!(!looks_like_detour(&all[4], &all, task), "window seen elsewhere in the run");
    }

    #[test]
    fn click_targets_come_from_the_payload() {
        let mut e = ev(1, "click", "Safari", "Portal");
        assert_eq!(click_target(&e), None);
        e.payload = Some(r#"{"target":{"role":"button","label":"Download remittance"}}"#.into());
        assert_eq!(click_target(&e).as_deref(), Some("button \"Download remittance\""));
        e.payload = Some(r#"{"target":{"role":"text field","label":""}}"#.into());
        assert_eq!(click_target(&e).as_deref(), Some("text field"));
        let segs = segment(&[], &[ev(0, "window_change", "Safari", "Portal"), e], 5_000, &SegmentConfig::default());
        assert_eq!(segs[0].clicks[0].target.as_deref(), Some("text field"));
    }

    #[test]
    fn short_glances_never_merge_across_apps() {
        // Calculator for 10 s, then quick Safari tab flicks with shortcuts, then Safari work.
        let events = vec![
            ev(0, "window_change", "Calculator", "Calculator"),
            ev(1_000, "click", "Calculator", "Calculator"),
            ev(10_000, "window_change", "Safari", "Expense Policy"),
            ev(10_200, "shortcut", "Safari", "Expense Policy"),
            ev(11_000, "window_change", "Safari", "Weather"),
            ev(12_000, "window_change", "Safari", "Supplier Portal"),
            ev(13_000, "click", "Safari", "Supplier Portal"),
            ev(20_000, "window_change", "System Settings", "Appearance"),
            ev(20_500, "shortcut", "System Settings", "Appearance"),
            ev(21_000, "window_change", "Finder", "work"),
            ev(22_000, "click", "Finder", "work"),
        ];
        let segs = segment(&[], &events, 30_000, &SegmentConfig::default());
        let apps: Vec<&str> = segs.iter().map(|s| s.app.as_str()).collect();
        assert_eq!(apps, vec!["Calculator", "Safari", "System Settings", "Finder"]);
        assert!(segs[0].shortcuts.is_empty(), "Safari's shortcut is not credited to Calculator");
        assert_eq!(segs[1].shortcuts, vec!["Cmd+S"]);
        assert_eq!((segs[1].start, segs[1].clicks.len()), (10_000, 1), "tab flicks joined the Safari step");
        assert_eq!(segs[2].duration_ms(), 1_000, "a glance with input stays its own step");
    }

    fn fr(id: i64, ts: i64, app: &str, trigger: FrameTrigger) -> Frame {
        Frame {
            id,
            run_id: 1,
            ts,
            path: format!("{id:04}.webp"),
            phash: String::new(),
            app: app.into(),
            window_title: "t".into(),
            w: 100,
            h: 100,
            trigger,
            ocr_text: None,
            redacted: false,
            deleted: false,
            mon_x: 0,
            mon_y: 0,
            mon_w: 100,
            mon_h: 100,
        }
    }

    #[test]
    fn splits_on_window_change_and_idle_and_click_gap() {
        let events = vec![
            ev(0, "window_change", "Mail", "Inbox"),
            ev(1_000, "click", "Mail", "Inbox"),
            ev(2_000, "click", "Mail", "Inbox"),
            ev(5_000, "keycount", "Mail", "Inbox"),
            ev(30_000, "window_change", "Safari", "Portal"),
            ev(31_000, "click", "Safari", "Portal"),
            ev(45_000, "click", "Safari", "Portal"), // 14 s after previous click
            ev(46_000, "shortcut", "Safari", "Portal"),
            ev(90_000, "click", "Safari", "Portal"), // idle 44 s
        ];
        let frames = vec![
            fr(1, 100, "Mail", FrameTrigger::Window),
            fr(2, 1_100, "Mail", FrameTrigger::Click),
            fr(3, 2_100, "Mail", FrameTrigger::Click),
            fr(4, 30_100, "Safari", FrameTrigger::Window),
            fr(5, 45_100, "Safari", FrameTrigger::Click),
            fr(6, 90_100, "Safari", FrameTrigger::Click),
        ];
        let segs = segment(&frames, &events, 100_000, &SegmentConfig::default());
        assert_eq!(segs.len(), 4, "{segs:#?}");
        assert_eq!(segs[0].app, "Mail");
        assert_eq!(segs[0].clicks.len(), 2);
        assert_eq!(segs[0].key_count, 5);
        assert_eq!(segs[0].end, 30_000);
        assert_eq!(segs[0].representative, Some(3), "click frame nearest the 15 s midpoint");
        assert_eq!(segs[1].app, "Safari");
        assert_eq!(segs[1].clicks.len(), 1);
        assert_eq!(segs[2].shortcuts, vec!["Cmd+S"]);
        assert_eq!(segs[2].representative, Some(5));
        assert_eq!(segs[3].start, 90_000);
        assert_eq!(segs[3].end, 100_000);
        assert_eq!(segs[3].frame_ids, vec![6]);
    }

    #[test]
    fn short_clickless_segments_merge() {
        let events = vec![
            ev(0, "window_change", "Finder", ""),
            ev(1_000, "window_change", "Safari", "Portal"), // Finder step 1 s long, no clicks
            ev(2_000, "click", "Safari", "Portal"),
        ];
        let frames = vec![
            fr(1, 50, "Finder", FrameTrigger::Window),
            fr(2, 2_100, "Safari", FrameTrigger::Click),
        ];
        let segs = segment(&frames, &events, 10_000, &SegmentConfig::default());
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].app, "Safari");
        assert_eq!(segs[0].start, 0, "the glance's time joins the step");
        assert_eq!(segs[0].frame_ids, vec![2], "its Finder screenshot does not");
        assert_eq!(segs[0].representative, Some(2));
    }

    #[test]
    fn empty_run_has_no_steps() {
        assert!(segment(&[], &[], 1_000, &SegmentConfig::default()).is_empty());
    }

    #[test]
    fn template_wording() {
        let seg = Segment {
            app: "Safari".into(),
            title: "Supplier portal".into(),
            clicks: vec![Click {
                target: None,
                ts: 0,
                x: 0,
                y: 0,
                button: "left".into(),
            }],
            shortcuts: vec!["Cmd+S".into()],
            key_count: 12,
            ..Default::default()
        };
        let (t, d) = template_description(&seg);
        assert_eq!(t, "Work in Safari: Supplier portal");
        assert_eq!(d, "1 click, shortcuts Cmd+S, 12 keys typed.");
        let (t, d) = template_description(&Segment::default());
        assert_eq!(t, "Work on screen");
        assert_eq!(d, "Looked at the screen.");
        assert_eq!(truncate("abcdef", 4), "abc…");
    }
}
