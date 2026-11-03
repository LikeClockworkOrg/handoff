//! Export of a reviewed run: a Markdown guide with click-annotated screenshots and a JSON
//! playbook an agent can follow. HTML export follows in M3.

pub mod annotate;
pub mod brand;
pub mod follow;
mod docx;
pub mod html;
pub mod json;
pub mod markdown;
pub mod pack;
mod pdf;
pub mod procedure;
pub mod video;

use handoff_analyze::DurationStats;
use handoff_store::{Event, Frame, Note, Run, Step, Task};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct ExportInput {
    pub task: Task,
    pub run: Run,
    /// Statistics over the task's finalised runs, when any.
    pub stats: Option<DurationStats>,
    pub steps: Vec<Step>,
    pub frames: Vec<Frame>,
    pub events: Vec<Event>,
    /// The person's notes; each step shows those covering its time.
    pub notes: Vec<Note>,
    pub include_typed: bool,
    /// Folder holding this run's frame files.
    pub run_dir: PathBuf,
    /// Areas of the frames to blur: text recognition found a personal detail there.
    pub masks: Vec<handoff_store::FrameMask>,
    /// The colours, fonts, logo and words to export in; the default changes nothing.
    pub brand: brand::Brand,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportResult {
    pub dir: String,
    pub guide_path: String,
    pub html_path: String,
    pub pdf_path: String,
    pub docx_path: String,
    pub playbook_path: String,
    pub images: usize,
}

/// The steps that go into the guide (detours left out unless kept), numbered from 0 again.
pub fn prepare_steps(steps: Vec<Step>) -> Vec<Step> {
    steps
        .into_iter()
        .filter(Step::included)
        .enumerate()
        .map(|(i, mut s)| {
            s.idx = i as i64;
            s
        })
        .collect()
}

/// Notes about a step's time span, in order.
pub fn notes_for<'a>(input: &'a ExportInput, step: &Step) -> Vec<&'a str> {
    input
        .notes
        .iter()
        .filter(|n| n.covers(step.started_at, step.ended_at))
        .map(|n| n.text.as_str())
        .collect()
}

/// `{"role": "button", "label": "Download remittance"}` recorded with a click, when there is one.
pub fn click_target(e: &Event) -> Option<serde_json::Value> {
    let v: serde_json::Value = serde_json::from_str(e.payload.as_deref()?).ok()?;
    v.get("target").filter(|t| t.is_object()).cloned()
}

/// Image file name used for a step's screenshot inside the export folder.
pub fn image_name(step_idx: i64) -> String {
    format!("images/step-{:02}.webp", step_idx + 1)
}

/// File name of a step's short clip (an animated GIF), when it has one.
pub fn clip_name(step_idx: i64) -> String {
    format!("images/step-{:02}-clip.gif", step_idx + 1)
}

/// The quick frames taken during the step's first drag, in order: a clip when there are three
/// or more.
pub fn clip_frames<'a>(input: &'a ExportInput, step: &Step) -> Vec<&'a Frame> {
    let Some(drag) = input
        .events
        .iter()
        .find(|e| e.kind == "drag" && e.ts >= step.started_at && e.ts <= step.ended_at)
    else {
        return Vec::new();
    };
    let ms = drag
        .payload
        .as_deref()
        .and_then(|p| serde_json::from_str::<serde_json::Value>(p).ok())
        .and_then(|v| v["ms"].as_i64())
        .unwrap_or(4_000);
    let mut frames: Vec<&Frame> = input
        .frames
        .iter()
        .filter(|f| f.trigger == handoff_store::FrameTrigger::Clip && !f.deleted)
        .filter(|f| f.ts >= drag.ts - 100 && f.ts <= drag.ts + ms + 500)
        .collect();
    frames.sort_by_key(|f| f.ts);
    if frames.len() >= 3 { frames } else { Vec::new() }
}

/// Lower-case, hyphenated folder-safe name.
pub fn slug(s: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in s.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() {
        "task".into()
    } else {
        out
    }
}

/// Typed-text bursts inside a time range, scrubbed of secrets. The screen text of the frame
/// just before each burst decides whether the whole burst is masked (password prompts).
pub fn typed_in(input: &ExportInput, start: i64, end: i64) -> Vec<String> {
    // Join bursts typed close together before scrubbing: a secret split across two bursts
    // (an older recording, or a pause mid-word) would otherwise slip past as fragments.
    let mut groups: Vec<(i64, i64, String)> = Vec::new(); // (first ts, last ts, text)
    for e in input.events.iter().filter(|e| e.kind == "typed" && e.ts >= start && e.ts <= end) {
        let Some(text) = e
            .payload
            .as_deref()
            .and_then(|p| serde_json::from_str::<serde_json::Value>(p).ok())
            .and_then(|v| v["text"].as_str().map(str::to_string))
        else {
            continue;
        };
        match groups.last_mut() {
            Some((_, last, joined)) if e.ts - *last < 3_000 => {
                joined.push_str(&text);
                *last = e.ts;
            }
            _ => groups.push((e.ts, e.ts, text)),
        }
    }
    groups
        .into_iter()
        .filter_map(|(first, _, text)| {
            let text = text.trim().to_string();
            if text.is_empty() {
                return None;
            }
            let before = input
                .frames
                .iter()
                .filter(|f| f.ts <= first)
                .last()
                .and_then(|f| f.ocr_text.as_deref())
                .unwrap_or("");
            Some(handoff_analyze::redact::scrub_typed(&text, before))
        })
        .collect()
}

/// OCR text of a frame, scrubbed.
pub fn screen_text(frame: &Frame) -> Option<String> {
    frame.ocr_text.as_deref().map(handoff_analyze::redact::scrub)
}

/// Clicks that fall inside a step's time range.
/// A scroll in a step, and the control clicked after it, which it was scrolling to.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ScrollTo {
    pub direction: String,
    /// Points.
    pub distance: i64,
    /// The label of the control clicked next, when a click followed in the step.
    pub to: Option<String>,
}

impl ScrollTo {
    /// "Scroll down to “Payment details”", for the guide.
    pub fn line(&self) -> String {
        match &self.to {
            Some(t) => format!("Scroll {} to “{}”", self.direction, t),
            None => format!("Scroll {}", self.direction),
        }
    }
}

/// The scrolls in a step, each with what was clicked after it (redacted like other text).
pub fn scrolls_in(events: &[Event], start: i64, end: i64) -> Vec<ScrollTo> {
    let within: Vec<&Event> = events.iter().filter(|e| e.ts >= start && e.ts <= end).collect();
    within
        .iter()
        .enumerate()
        .filter(|(_, e)| e.kind == "scroll")
        .filter_map(|(i, e)| {
            let p: serde_json::Value = serde_json::from_str(e.payload.as_deref()?).ok()?;
            let to = within[i + 1..]
                .iter()
                .take_while(|n| n.kind != "scroll")
                .find(|n| n.kind == "click")
                .and_then(|c| click_target(c)?.get("label")?.as_str().map(str::trim).map(String::from))
                .filter(|l| !l.is_empty())
                .map(|l| handoff_analyze::redact::scrub(&l));
            Some(ScrollTo {
                direction: p.get("direction")?.as_str()?.to_string(),
                distance: p.get("distance").and_then(|d| d.as_i64()).unwrap_or(0),
                to,
            })
        })
        .collect()
}

pub fn clicks_in(events: &[Event], start: i64, end: i64) -> Vec<&Event> {
    events
        .iter()
        .filter(|e| e.kind == "click" && e.ts >= start && e.ts <= end)
        .collect()
}

/// Write `guide.md`, `playbook.json` and `images/` under `<dest>/<task-slug>-<date>/`.
/// The input with every model-written text scrubbed of secrets: the model may repeat what it
/// was shown, so titles, descriptions, the summary and prerequisites get the same redaction as
/// typed text. The recorder's own notes are left as written.
pub fn scrubbed(input: &ExportInput) -> ExportInput {
    use handoff_analyze::redact::scrub;
    let mut out = input.clone();
    for s in &mut out.steps {
        s.title = scrub(&s.title);
        s.description = scrub(&s.description);
    }
    out.run.summary = out.run.summary.as_deref().map(scrub);
    out.run.prerequisites = out.run.prerequisites.iter().map(|p| scrub(p)).collect();
    // Page titles carry addresses too: a webmail tab is titled with the account's email.
    for f in &mut out.frames {
        f.window_title = scrub(&f.window_title);
    }
    for e in &mut out.events {
        e.window_title = scrub(&e.window_title);
    }
    out
}

pub fn export(input: &ExportInput, dest: &Path) -> anyhow::Result<ExportResult> {
    let input = &scrubbed(input);
    let date = chrono::DateTime::from_timestamp_millis(input.run.started_at)
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| "undated".into());
    let dir = dest.join(format!("{}-{}", slug(&input.task.name), date));
    std::fs::create_dir_all(dir.join("images"))?;
    // The brand's logo goes into images/ and the brand into brand.json, for the guide's later
    // readers: the video overview and the Follow window.
    let exported_brand = input.brand.write_into(&dir)?;
    let input = &ExportInput { brand: brand::Brand { logo: exported_brand.logo.clone(), ..input.brand.clone() }, ..input.clone() };

    let frames: HashMap<i64, &Frame> = input.frames.iter().map(|f| (f.id, f)).collect();
    let mut images = 0;
    for step in &input.steps {
        let Some(frame) = step.frame_id.and_then(|id| frames.get(&id)) else {
            continue;
        };
        let src = input.run_dir.join(&frame.path);
        let Ok(img) = image::open(&src) else {
            continue;
        };
        let mut img = img.to_rgba8();
        for m in input.masks.iter().filter(|m| m.active && m.frame_id == frame.id) {
            annotate::pixelate(&mut img, m.x, m.y, m.w, m.h);
        }
        let points: Vec<(i32, i32)> = clicks_in(&input.events, step.started_at, step.ended_at)
            .iter()
            .filter_map(|e| frame.to_image_point(e.x?, e.y?))
            .collect();
        annotate::mark_clicks_in(&mut img, &points, input.brand.marker());
        if let Some(m) = &step.markup {
            img = annotate::apply_markup(img, m);
        }
        let out = dir.join(image_name(step.idx));
        img.save(&out)?;
        images += 1;
        let clip = clip_frames(input, step);
        if !clip.is_empty() {
            let frames: Vec<(std::path::PathBuf, Vec<(i32, i32, u32, u32)>)> = clip
                .iter()
                .map(|f| {
                    let blur = input.masks.iter().filter(|m| m.active && m.frame_id == f.id).map(|m| (m.x, m.y, m.w, m.h)).collect();
                    (input.run_dir.join(&f.path), blur)
                })
                .collect();
            annotate::write_clip(&frames, &dir.join(clip_name(step.idx)))?;
        }
    }

    let guide_path = dir.join("guide.md");
    let md = markdown::guide(input);
    std::fs::write(&guide_path, &md)?;
    let pdf_path = dir.join("guide.pdf");
    pdf::write(&md, &dir, &input.task.name, &pdf_path, &input.brand)?;
    let docx_path = dir.join("guide.docx");
    docx::write(&md, &dir, &docx_path, &input.brand)?;
    docx::write_markdown_zip(&dir, &dir.join("guide-for-notion.zip"))?;
    let playbook_path = dir.join("playbook.json");
    std::fs::write(
        &playbook_path,
        serde_json::to_string_pretty(&json::playbook(input))?,
    )?;
    let html_path = dir.join("guide.html");
    std::fs::write(&html_path, html::guide(input, &dir))?;

    Ok(ExportResult {
        dir: dir.display().to_string(),
        guide_path: guide_path.display().to_string(),
        html_path: html_path.display().to_string(),
        pdf_path: pdf_path.display().to_string(),
        docx_path: docx_path.display().to_string(),
        playbook_path: playbook_path.display().to_string(),
        images,
    })
}

/// A short sample guide in `brand`, as `sample.pdf` in `dir`: what the settings' "Export a
/// sample PDF" shows.
pub fn brand_sample(dir: &Path, brand: &brand::Brand) -> anyhow::Result<PathBuf> {
    std::fs::create_dir_all(dir.join("images"))?;
    let exported = brand.write_into(dir)?;
    let b = brand::Brand { logo: exported.logo, ..brand.clone() };
    // A window-like screenshot with a click marked.
    let mut img = image::RgbaImage::from_pixel(1200, 700, image::Rgba([246, 246, 248, 255]));
    for (x, y, w, h, c) in [(0, 0, 1200, 56, 226u8), (60, 120, 520, 40, 210), (60, 190, 760, 40, 220), (60, 260, 400, 40, 220), (500, 330, 200, 50, 190)] {
        for px in x..x + w {
            for py in y..y + h {
                img.put_pixel(px, py, image::Rgba([c, c, c.saturating_add(8), 255]));
            }
        }
    }
    annotate::mark_clicks_in(&mut img, &[(600, 355)], b.marker());
    img.save(dir.join("images/sample.png"))?;
    let md = format!(
        "{}# Pay supplier invoices\n\n**Usually takes 14 min (9 to 22 min), 5 runs.**\n\nPays the month's supplier invoices through the portal.\n\nRecorded 3 November 2026 {}: 2 steps, 1 screenshot.\n\n## Before you start\n\n- A login for the supplier portal\n\n## Steps\n\n### 1. Open the supplier portal\n\nIn Safari, sign in with the finance account.\n\n> **Why:** the portal signs you out after 15 minutes, so have the invoices ready first.\n\n![Step 1](images/sample.png)\n\n*Where: Safari · 1 click ({})*\n\n### 2. Download the unpaid invoices\n\nExport them from the Invoices page as a CSV file.\n",
        b.md_logo(),
        b.credit(),
        b.marked()
    );
    let out = dir.join("sample.pdf");
    pdf::write(&md, dir, "Pay supplier invoices", &out, &b)?;
    Ok(out)
}

#[cfg(test)]
pub(crate) mod fixture {
    use super::*;
    use handoff_store::{FrameTrigger, RunStatus};

    pub fn input(run_dir: PathBuf) -> ExportInput {
        let frame = |id: i64, ts: i64| Frame {
            id,
            run_id: 1,
            ts,
            path: format!("{id:04}.webp"),
            phash: String::new(),
            app: "Safari".into(),
            window_title: "Supplier portal".into(),
            w: 200,
            h: 100,
            trigger: FrameTrigger::Click,
            ocr_text: Some("Login\nWelcome".into()),
            redacted: false,
            deleted: false,
            mon_x: 0,
            mon_y: 0,
            mon_w: 2000,
            mon_h: 1000,
        };
        let click = |ts: i64, x: i32, y: i32| Event {
            id: ts,
            run_id: 1,
            ts,
            kind: "click".into(),
            x: Some(x),
            y: Some(y),
            button: Some("left".into()),
            keys: None,
            app: "Safari".into(),
            window_title: "Supplier portal".into(),
            payload: None,
        };
        let typed = Event {
            id: 99,
            run_id: 1,
            ts: 1_700_000_250_000,
            kind: "typed".into(),
            x: None,
            y: None,
            button: None,
            keys: None,
            app: "Safari".into(),
            window_title: "Supplier portal".into(),
            payload: Some(r#"{"count":4,"text":"acme"}"#.into()),
        };
        ExportInput {
            task: Task {
                id: 1,
                name: "Pay supplier invoices".into(),
                created_at: 0,
                notes: String::new(),
            },
            run: Run {
                id: 1,
                task_id: 1,
                started_at: 1_700_000_000_000,
                ended_at: Some(1_700_000_600_000),
                paused_ms: 60_000,
                status: RunStatus::Final,
                notes: String::new(),
                summary: Some("Pays the month's supplier invoices through the portal.".into()),
                prerequisites: vec!["Portal login".into()],
            },
            stats: Some(DurationStats {
                count: 3,
                median_ms: 540_000,
                min_ms: 480_000,
                max_ms: 720_000,
                p25_ms: None,
                p75_ms: None,
            }),
            steps: vec![
                Step {
                    id: 1,
                    run_id: 1,
                    idx: 0,
                    started_at: 1_700_000_000_000,
                    ended_at: 1_700_000_120_000,
                    app: "Safari".into(),
                    title: "Open the supplier portal".into(),
                    description: "Go to the portal and log in.".into(),
                    frame_id: Some(1),
                    confidence: Some(0.8),
                    user_edited: false,
                    detour: false,
                    keep: None,
                    markup: None,
                },
                Step {
                    id: 2,
                    run_id: 1,
                    idx: 1,
                    started_at: 1_700_000_120_000,
                    ended_at: 1_700_000_600_000,
                    app: "Safari".into(),
                    title: "Approve each invoice".into(),
                    description: String::new(),
                    frame_id: Some(2),
                    confidence: None,
                    user_edited: true,
                    detour: false,
                    keep: None,
                    markup: None,
                },
            ],
            frames: vec![frame(1, 1_700_000_010_000), frame(2, 1_700_000_300_000)],
            notes: vec![Note {
                id: 1,
                run_id: 1,
                created_at: 1_700_000_700_000,
                start_ts: 1_700_000_200_000,
                end_ts: 1_700_000_200_000,
                text: "Only approve if the PO number matches".into(),
                source: "voice".into(),
            }],
            events: vec![
                click(1_700_000_005_000, 1000, 500),
                click(1_700_000_200_000, 100, 100),
                typed,
            ],
            include_typed: true,
            run_dir,
            masks: Vec::new(),
            brand: Default::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs() {
        assert_eq!(slug("Pay supplier invoices!"), "pay-supplier-invoices");
        assert_eq!(slug("  Ünïcode  ok "), "ünïcode-ok");
        assert_eq!(slug("!!!"), "task");
    }

    #[test]
    fn export_writes_guide_playbook_and_images() {
        let dir = tempfile::tempdir().unwrap();
        let run_dir = dir.path().join("run");
        std::fs::create_dir_all(&run_dir).unwrap();
        for id in [1, 2] {
            image::RgbaImage::from_pixel(200, 100, image::Rgba([240, 240, 240, 255]))
                .save(run_dir.join(format!("{id:04}.webp")))
                .unwrap();
        }
        let input = fixture::input(run_dir);
        let dest = dir.path().join("out");
        let r = export(&input, &dest).unwrap();
        assert_eq!(r.images, 2);
        assert!(Path::new(&r.guide_path).is_file());
        assert!(Path::new(&r.playbook_path).is_file());
        let html = std::fs::read_to_string(&r.html_path).unwrap();
        assert!(html.contains("data:image/webp;base64,"));
        assert!(r.dir.ends_with("pay-supplier-invoices-2023-11-14"));
        let guide = std::fs::read_to_string(&r.guide_path).unwrap();
        assert!(guide.contains("# Pay supplier invoices"));
        assert!(guide.contains("images/step-01.webp"));
        // The click at (1000, 500) on a 2000x1000 monitor lands mid-image and gets a red marker.
        let img = image::open(dest.join("pay-supplier-invoices-2023-11-14/images/step-01.webp"))
            .unwrap()
            .to_rgba8();
        assert_eq!(img.get_pixel(100, 50), &image::Rgba([220, 38, 38, 255]));
        assert_eq!(img.get_pixel(5, 5), &image::Rgba([240, 240, 240, 255]));
    }
}

#[cfg(test)]
mod prepare_tests {
    use super::*;

    #[test]
    fn left_out_steps_are_dropped_and_the_rest_renumbered() {
        let mut input = fixture::input(std::path::PathBuf::from("/nonexistent"));
        input.steps[0].detour = true;
        let kept = prepare_steps(input.steps.clone());
        assert_eq!(kept.len(), 1);
        assert_eq!((kept[0].idx, kept[0].title.as_str()), (0, "Approve each invoice"));
        input.steps[0].keep = Some(true);
        assert_eq!(prepare_steps(input.steps).len(), 2, "a detour the person kept stays");
    }

    #[test]
    fn notes_show_in_the_guides() {
        let input = fixture::input(std::path::PathBuf::from("/nonexistent"));
        assert!(markdown::guide(&input).contains("> **Why:** Only approve if the PO number matches"));
        let dir = std::env::temp_dir();
        assert!(html::guide(&input, &dir).contains("<strong>Why:</strong> Only approve if the PO number matches"));
    }

    #[test]
    fn click_targets_reach_the_playbook() {
        let mut input = fixture::input(std::path::PathBuf::from("/nonexistent"));
        let click = input.events.iter_mut().find(|e| e.kind == "click").unwrap();
        click.payload = Some(r#"{"target":{"role":"button","label":"Approve"}}"#.into());
        let v = json::playbook(&input);
        let clicks: Vec<&serde_json::Value> = v["steps"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|s| s["clicks"].as_array().unwrap())
            .collect();
        assert!(clicks.iter().any(|c| c["target"]["label"] == "Approve"));
    }
}

#[cfg(test)]
mod typed_tests {
    use super::*;

    #[test]
    fn secrets_split_across_bursts_are_still_redacted() {
        let mut input = fixture::input(std::path::PathBuf::from("/nonexistent"));
        input.include_typed = true;
        let t0 = input.run.started_at + 1_000;
        let burst = |i: i64, text: &str| Event {
            id: 100 + i,
            run_id: 1,
            ts: t0 + i * 1_200,
            kind: "typed".into(),
            x: None,
            y: None,
            button: None,
            keys: None,
            app: "TextEdit".into(),
            window_title: String::new(),
            payload: Some(serde_json::json!({ "count": text.len(), "text": text }).to_string()),
        };
        input.events = vec![
            burst(0, "Contact jane.doe@example.c"),
            burst(1, "om card 4111 1111"),
            burst(2, " 1111 1111 done"),
        ];
        let typed = typed_in(&input, input.run.started_at, input.run.started_at + 60_000);
        assert_eq!(typed.len(), 1, "bursts typed in one go are one");
        assert!(!typed[0].contains("jane.doe") && !typed[0].contains("4111"), "got {}", typed[0]);
        assert!(typed[0].contains("[redacted]"));
        let v = json::playbook(&input);
        let raw = v["events"].to_string();
        assert!(!raw.contains("4111") && !raw.contains("example.c"), "raw events carry no typed text");
    }
}

#[cfg(test)]
mod scroll_tests {
    use super::*;

    fn ev(ts: i64, kind: &str, payload: &str) -> Event {
        Event {
            id: ts,
            run_id: 1,
            ts,
            kind: kind.into(),
            x: Some(10),
            y: Some(10),
            button: None,
            keys: None,
            app: "Safari".into(),
            window_title: "Supplier".into(),
            payload: Some(payload.into()),
        }
    }

    #[test]
    fn a_scroll_names_what_was_clicked_after_it() {
        let events = [
            ev(1, "scroll", r#"{"direction":"down","distance":900}"#),
            ev(2, "click", r#"{"target":{"role":"button","label":"Mark as checked"}}"#),
            ev(3, "scroll", r#"{"direction":"up","distance":300}"#),
        ];
        let s = scrolls_in(&events, 0, 10);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].line(), "Scroll down to “Mark as checked”");
        assert_eq!(s[0].distance, 900);
        assert_eq!(s[1].line(), "Scroll up", "nothing clicked after it");
        assert!(scrolls_in(&events, 4, 10).is_empty(), "outside the step");
    }
}

#[cfg(test)]
mod scrub_tests {
    use super::*;

    #[test]
    fn model_text_is_redacted_in_every_export() {
        let mut input = fixture::input(std::path::PathBuf::from("/nonexistent"));
        input.steps[0].description =
            "Type 'Contact jane.doe@example.com card 4111 1111 1111 1111'. Values used: 4111 1111 1111 1111.".into();
        input.run.summary = Some("Mail jane.doe@example.com when done.".into());
        for f in &mut input.frames {
            f.window_title = "Inbox (3) - jane.doe@example.com - Mail".into();
        }
        for e in &mut input.events {
            e.window_title = "Inbox (3) - jane.doe@example.com - Mail".into();
        }
        let dir = tempfile::tempdir().unwrap();
        let r = export(&input, dir.path()).unwrap();
        for path in [&r.guide_path, &r.html_path, &r.playbook_path] {
            let text = std::fs::read_to_string(path).unwrap();
            assert!(!text.contains("4111") && !text.contains("jane.doe@"), "{path} leaks a secret");
            assert!(text.contains("[redacted]"), "{path} shows the redaction");
        }
        let md = std::fs::read_to_string(&r.guide_path).unwrap();
        assert!(md.contains("Only approve if the PO number matches"), "notes are left as written");
    }
}

#[cfg(test)]
mod brand_tests {
    use super::*;
    use crate::brand::Brand;

    fn exported(brand: Brand) -> (tempfile::TempDir, ExportResult) {
        let dir = tempfile::tempdir().unwrap();
        let run_dir = dir.path().join("run");
        std::fs::create_dir_all(&run_dir).unwrap();
        for id in [1, 2] {
            image::RgbaImage::from_pixel(200, 100, image::Rgba([240, 240, 240, 255])).save(run_dir.join(format!("{id:04}.webp"))).unwrap();
        }
        let input = ExportInput { brand, ..fixture::input(run_dir) };
        let r = export(&input, &dir.path().join("out")).unwrap();
        (dir, r)
    }

    fn read(p: &str) -> String {
        std::fs::read_to_string(p).unwrap()
    }

    fn docx_part(path: &str, part: &str) -> String {
        let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        let mut s = String::new();
        std::io::Read::read_to_string(&mut zip.by_name(part).unwrap(), &mut s).unwrap();
        s
    }

    /// The default brand changes nothing: today's stylesheet, Word styles, wording and marker.
    #[test]
    fn the_default_brand_exports_as_before() {
        let (_d, r) = exported(Brand::default());
        let html = read(&r.html_path);
        assert!(html.contains(&format!("<style>{}</style>", html::STYLE)), "the stylesheet is today's, nothing added");
        assert!(!html.contains("brand-logo") && !html.contains("@font-face"));
        assert!(html.contains("Recorded 14 November 2023 with Handoff:"));
        assert!(html.contains("<footer>Made with Handoff. The same guide is in guide.md and playbook.json next to this file.</footer>"));
        assert!(html.contains("(marked in red)"));
        let md = read(&r.guide_path);
        assert!(md.starts_with("# Pay supplier invoices\n"));
        assert!(md.contains("Recorded 14 November 2023 with Handoff:"));
        assert!(docx_part(&r.docx_path, "word/styles.xml").contains("w:ascii=\"Calibri\""));
        assert!(!docx_part(&r.docx_path, "word/styles.xml").contains("<w:color"));
        assert!(!Path::new(&r.dir).join(brand::FILE).exists(), "no brand.json for the default");
        assert!(!Path::new(&r.dir).join(brand::LOGO).exists());
    }

    #[test]
    fn a_brand_reaches_every_format() {
        let logo_dir = tempfile::tempdir().unwrap();
        let logo = logo_dir.path().join("acme.png");
        image::RgbaImage::from_pixel(120, 40, image::Rgba([10, 124, 62, 255])).save(&logo).unwrap();
        let brand = Brand {
            name: "Acme".into(),
            accent: Some("#0a7c3e".into()),
            text: Some("#222222".into()),
            muted: Some("#555555".into()),
            marker: Some("#ff00ff".into()),
            heading_font: Some("inter".into()),
            body_font: Some("source-serif-4".into()),
            logo: Some(logo.display().to_string()),
            organisation: Some("Acme Ltd".into()),
            footer: Some("Internal use only".into()),
        };
        let (_d, r) = exported(brand);
        let dir = Path::new(&r.dir);

        // HTML: colours, embedded fonts, the logo, the words.
        let html = read(&r.html_path);
        assert!(html.contains("--accent:#0a7c3e;") && html.contains("--text:#222222;"));
        // Dark mode keeps light text: the brand's dark text would vanish on the dark page.
        let dark = html.rsplit("@media (prefers-color-scheme: dark)").next().unwrap();
        assert!(dark.contains("--text:#eef0f3;") && dark.contains("--muted:#a0a7b3;"), "{dark}");
        assert!(html.contains("font-family:\"BrandHeading\"") && html.contains("font-family:\"BrandBody\""));
        assert!(html.contains("<img class=\"brand-logo\" alt=\"Acme Ltd\" src=\"data:image/png;base64,"));
        assert!(html.contains("Recorded 14 November 2023 by Acme Ltd:"));
        assert!(html.contains("<footer>Internal use only. Made with Handoff."));
        assert!(html.contains("(marked)") && !html.contains("marked in red"));

        // Markdown: the logo line and the credit; the logo is in the folder.
        let md = read(&r.guide_path);
        assert!(md.starts_with("![Logo](images/logo.png)\n\n# Pay supplier invoices"));
        assert!(md.contains("by Acme Ltd"));
        assert!(dir.join(brand::LOGO).exists());
        let notion = zip::ZipArchive::new(std::fs::File::open(dir.join("guide-for-notion.zip")).unwrap()).unwrap();
        assert!(notion.file_names().any(|n| n == brand::LOGO), "the Notion zip has the logo its Markdown shows");

        // PDF: the brand's fonts are embedded.
        let pdf = std::fs::read(&r.pdf_path).unwrap();
        let has = |s: &[u8]| pdf.windows(s.len()).any(|w| w == s);
        assert!(has(b"Inter-Bold") && has(b"SourceSerif4-Regular"), "brand fonts embedded");
        assert!(!has(b"NotoSans"), "Noto Sans is not used");

        // Word: the fonts and colours in its styles, the logo as its first picture.
        let styles = docx_part(&r.docx_path, "word/styles.xml");
        assert!(styles.contains("w:ascii=\"Source Serif 4\"") && styles.contains("w:ascii=\"Inter\""));
        assert!(styles.contains("<w:color w:val=\"0A7C3E\"/>") && styles.contains("<w:color w:val=\"222222\"/>"));
        assert!(docx_part(&r.docx_path, "word/document.xml").contains("<w:color w:val=\"555555\"/>") || !md.contains('*'), "muted words in the brand's colour");

        // Screenshots: the click marker in the brand's colour.
        let img = image::open(dir.join("images/step-01.webp")).unwrap().to_rgba8();
        assert_eq!(img.get_pixel(100, 50), &image::Rgba([255, 0, 255, 255]));

        // brand.json for the video and the Follow window.
        let kept = Brand::read_from(dir);
        assert_eq!((kept.accent.as_deref(), kept.organisation.as_deref()), (Some("#0a7c3e"), Some("Acme Ltd")));
        assert_eq!(kept.logo_path(), Some(dir.join(brand::LOGO)));
    }
}
