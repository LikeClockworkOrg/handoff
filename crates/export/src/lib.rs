//! Export of a reviewed run: a Markdown guide with click-annotated screenshots and a JSON
//! playbook an agent can follow. HTML export follows in M3.

pub mod annotate;
pub mod html;
pub mod json;
pub mod markdown;

use handoff_analyze::DurationStats;
use handoff_store::{Event, Frame, Run, Step, Task};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub struct ExportInput {
    pub task: Task,
    pub run: Run,
    /// Statistics over the task's finalised runs, when any.
    pub stats: Option<DurationStats>,
    pub steps: Vec<Step>,
    pub frames: Vec<Frame>,
    pub events: Vec<Event>,
    pub include_typed: bool,
    /// Folder holding this run's frame files.
    pub run_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportResult {
    pub dir: String,
    pub guide_path: String,
    pub html_path: String,
    pub playbook_path: String,
    pub images: usize,
}

/// Image file name used for a step's screenshot inside the export folder.
pub fn image_name(step_idx: i64) -> String {
    format!("images/step-{:02}.webp", step_idx + 1)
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
    input
        .events
        .iter()
        .filter(|e| e.kind == "typed" && e.ts >= start && e.ts <= end)
        .filter_map(|e| {
            let text = e
                .payload
                .as_deref()
                .and_then(|p| serde_json::from_str::<serde_json::Value>(p).ok())
                .and_then(|v| v["text"].as_str().map(|t| t.trim().to_string()))
                .filter(|t| !t.is_empty())?;
            let before = input
                .frames
                .iter()
                .filter(|f| f.ts <= e.ts)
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
pub fn clicks_in(events: &[Event], start: i64, end: i64) -> Vec<&Event> {
    events
        .iter()
        .filter(|e| e.kind == "click" && e.ts >= start && e.ts <= end)
        .collect()
}

/// Write `guide.md`, `playbook.json` and `images/` under `<dest>/<task-slug>-<date>/`.
pub fn export(input: &ExportInput, dest: &Path) -> anyhow::Result<ExportResult> {
    let date = chrono::DateTime::from_timestamp_millis(input.run.started_at)
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| "undated".into());
    let dir = dest.join(format!("{}-{}", slug(&input.task.name), date));
    std::fs::create_dir_all(dir.join("images"))?;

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
        let points: Vec<(i32, i32)> = clicks_in(&input.events, step.started_at, step.ended_at)
            .iter()
            .filter_map(|e| frame.to_image_point(e.x?, e.y?))
            .collect();
        annotate::mark_clicks(&mut img, &points);
        let out = dir.join(image_name(step.idx));
        img.save(&out)?;
        images += 1;
    }

    let guide_path = dir.join("guide.md");
    std::fs::write(&guide_path, markdown::guide(input))?;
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
        playbook_path: playbook_path.display().to_string(),
        images,
    })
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
                },
            ],
            frames: vec![frame(1, 1_700_000_010_000), frame(2, 1_700_000_300_000)],
            events: vec![
                click(1_700_000_005_000, 1000, 500),
                click(1_700_000_200_000, 100, 100),
                typed,
            ],
            include_typed: true,
            run_dir,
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
