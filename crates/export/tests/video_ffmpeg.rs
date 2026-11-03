//! The video overview made for real, with the bundled ffmpeg, from synthetic exported guides:
//! a long procedure (sometimes-steps, alternatives, click points, more than 90 seconds' worth)
//! and a recording with a drag clip. Checks the MP4 by reading its own boxes, so it runs the
//! same on macOS, Windows and Linux, where CI makes the video on each.
//!
//! The ffmpeg is `$HANDOFF_FFMPEG`, else `src-tauri/binaries/handoff-ffmpeg-<target>` as
//! scripts/fetch-ffmpeg.sh leaves it. Without one the tests say so and pass, unless
//! `HANDOFF_REQUIRE_FFMPEG=1` (set in CI).

use handoff_export::follow::read_guide;
use handoff_export::video::{self, captions, frames, timeline};
use image::{Rgba, RgbaImage};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn ffmpeg() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("HANDOFF_FFMPEG") {
        return Some(PathBuf::from(p));
    }
    let target = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "aarch64-apple-darwin",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("windows", "x86_64") => "x86_64-pc-windows-msvc.exe",
        _ => return None,
    };
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/binaries").join(format!("handoff-ffmpeg-{target}"));
    if p.exists() {
        return Some(p);
    }
    assert!(
        std::env::var("HANDOFF_REQUIRE_FFMPEG").is_err(),
        "no bundled ffmpeg at {}: run scripts/fetch-ffmpeg.sh",
        p.display()
    );
    eprintln!("skipped: no bundled ffmpeg at {} (scripts/fetch-ffmpeg.sh)", p.display());
    None
}

/// A screenshot-like picture: a window with a title bar and a few "controls", different per step.
fn screenshot(path: &Path, n: usize) {
    let (w, h) = (1440, 900);
    let mut img = RgbaImage::from_pixel(w, h, Rgba([246, 246, 248, 255]));
    for x in 0..w {
        for y in 0..44 {
            img.put_pixel(x, y, Rgba([222, 222, 226, 255]));
        }
    }
    for k in 0..6u32 {
        let (x0, y0) = (80 + (k * 210 + n as u32 * 37) % 1100, 120 + k * 120);
        for x in x0..(x0 + 180).min(w) {
            for y in y0..(y0 + 48).min(h) {
                img.put_pixel(x, y, Rgba([(40 * k) as u8, 99, (214 - 20 * k) as u8, 255]));
            }
        }
    }
    img.save(path).unwrap();
}

/// A short looping GIF, like a drag's clip.
fn clip(path: &Path) {
    use image::codecs::gif::{GifEncoder, Repeat};
    let mut enc = GifEncoder::new(std::fs::File::create(path).unwrap());
    enc.set_repeat(Repeat::Infinite).unwrap();
    for k in 0..6u32 {
        let mut f = RgbaImage::from_pixel(720, 450, Rgba([246, 246, 248, 255]));
        for x in 100..(140 + k * 80) {
            for y in 200..220 {
                f.put_pixel(x, y, Rgba([10, 99, 214, 255]));
            }
        }
        enc.encode_frame(image::Frame::new(f)).unwrap();
    }
}

fn write(dir: &Path, playbook: &Value) {
    std::fs::write(dir.join("playbook.json"), serde_json::to_string_pretty(playbook).unwrap()).unwrap();
    std::fs::write(dir.join("guide.html"), "<html><body>\n<h1>Guide</h1>\n<p>Steps</p></body></html>").unwrap();
}

/// A procedure of 30 steps: 22 always done, 6 only sometimes, and one choice of two ways.
fn procedure(dir: &Path) {
    std::fs::create_dir_all(dir.join("images")).unwrap();
    let mut steps = Vec::new();
    for i in 0..30usize {
        let image = format!("images/step-{:02}.png", i + 1);
        screenshot(&dir.join(&image), i);
        let (kind, group, condition) = match i {
            5 | 9 | 13 | 17 | 21 | 25 => ("conditional", Value::Null, json!("When the invoice is over 10,000")),
            27 | 28 => ("alternative", json!(1), Value::Null),
            _ => ("core", Value::Null, Value::Null),
        };
        steps.push(json!({
            "index": i + 1, "kind": kind, "group": group, "condition": condition,
            // Long titles, as a model writes them for a busy step: at least eight words.
            "title": format!("Check the supplier invoice number {} against the purchase order total", i + 1),
            "detail": "", "app": "Safari", "window_title": "Supplier portal", "targets": [],
            "occurs_in": 4, "notes": [], "median_ms": 12000, "image": image,
            "clicks": [{ "image": { "x": 300 + (i * 31) % 900, "y": 160 + (i * 47) % 600 } }],
        }));
    }
    write(dir, &json!({
        "schema_version": 1, "generator": "handoff", "task": "Pay supplier invoices",
        "procedure": { "of_runs": 4, "built_at": 0, "steps": steps },
    }));
}

/// A recording of 4 steps, the third with a drag clip.
fn recording(dir: &Path) {
    std::fs::create_dir_all(dir.join("images")).unwrap();
    let mut steps = Vec::new();
    for i in 0..4usize {
        let image = format!("images/step-{:02}.png", i + 1);
        screenshot(&dir.join(&image), i);
        let clip_name = (i == 2).then(|| format!("images/step-{:02}-clip.gif", i + 1));
        if let Some(c) = &clip_name {
            clip(&dir.join(c));
        }
        steps.push(json!({
            "index": i + 1, "title": format!("Open the approval page {}", i + 1), "detail": "", "app": "Safari",
            "image": image, "clip": clip_name, "clicks": [{ "image": { "x": 700, "y": 400 } }],
        }));
    }
    write(dir, &json!({ "schema_version": 1, "generator": "handoff", "task": "Set an approval limit", "steps": steps }));
}

/// An MP4's duration in seconds and whether it holds H.264, from its `mvhd` and `avc1` boxes.
fn mp4(path: &Path) -> (f64, bool) {
    let data = std::fs::read(path).unwrap();
    assert_eq!(&data[4..8], b"ftyp", "an MP4 starts with ftyp");
    let at = data.windows(4).position(|w| w == b"mvhd").expect("an mvhd box");
    let v = data[at + 4];
    let (scale, duration) = if v == 1 {
        (u32::from_be_bytes(data[at + 24..at + 28].try_into().unwrap()) as f64, u64::from_be_bytes(data[at + 28..at + 36].try_into().unwrap()) as f64)
    } else {
        (u32::from_be_bytes(data[at + 16..at + 20].try_into().unwrap()) as f64, u32::from_be_bytes(data[at + 20..at + 24].try_into().unwrap()) as f64)
    };
    (duration / scale, data.windows(4).any(|w| w == b"avc1"))
}

#[test]
fn a_long_procedure_makes_a_video_within_the_time_limit() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    procedure(dir.path());
    let guide = read_guide(dir.path()).unwrap();
    // The two ways are one page: 29 pages, every step with its click point.
    assert_eq!(guide.pages.len(), 29);
    assert!(guide.pages.iter().all(|p| !p.choices[0].clicks.is_empty()), "procedure clicks are read");
    // Every title is long, so every one would go to the model.
    assert_eq!(captions::to_shorten(&guide).len(), 29);

    let caps = captions::complete(&guide, &[]);
    let plan = timeline::plan(&guide, &caps, video::Length::Standard);
    assert_eq!(plan.left_out, 6, "the sometimes-steps are left out to keep it short");
    assert!(plan.shots.iter().any(|s| s.tag.as_deref() == Some("One of 2 ways, depending on the case")));
    let expected = frames::frame_count(&plan) as f64 / frames::FPS as f64;
    assert!(expected <= timeline::MAX_SECS as f64 + 0.05, "{expected}");

    let started = std::time::Instant::now();
    let out = video::make(&guide, &caps, video::Length::Standard, &ffmpeg, |_, _| {}).unwrap();
    let (secs, h264) = mp4(&out);
    eprintln!("{:.1} s of video in {:.1} s", secs, started.elapsed().as_secs_f32());
    assert!(h264, "H.264");
    assert!((secs - expected).abs() < 0.05, "{secs} s, timeline {expected} s");
    assert!(!dir.path().join("overview.mp4.part").exists(), "no half-written file left");
    let html = std::fs::read_to_string(dir.path().join("guide.html")).unwrap();
    assert!(html.contains("src=\"overview.mp4\""));
}

#[test]
fn each_length_makes_a_video_as_long_as_its_estimate() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    procedure(dir.path());
    let guide = read_guide(dir.path()).unwrap();
    let caps = captions::complete(&guide, &[]);
    for (length, max) in [(video::Length::Short, Some(45.0)), (video::Length::Full, None)] {
        let e = video::estimate(&guide, &caps, length);
        let out = video::make(&guide, &caps, length, &ffmpeg, |_, _| {}).unwrap();
        let (secs, _) = mp4(&out);
        eprintln!("{length:?}: {secs:.1} s, {} of {} steps", e.shown, e.steps);
        assert!((secs - e.secs as f64).abs() < 0.05, "{length:?}: {secs} s, estimate {} s", e.secs);
        // The limit gives way only when every step is already as short as it gets.
        if let Some(max) = max {
            let plan = timeline::plan(&guide, &caps, length);
            let at_min = plan.shots.iter().all(|s| (s.secs - timeline::SHORT_MIN_STEP_SECS).abs() < 0.04);
            assert!(secs <= max + 0.05 || at_min, "{length:?}: {secs}");
        }
    }
    assert_eq!(video::estimate(&guide, &caps, video::Length::Full).shown, 29, "Full shows every step");
    assert_eq!(video::estimate(&guide, &caps, video::Length::Short).left_out, 6);
}

#[test]
fn a_recording_with_a_clip_makes_its_video() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    recording(dir.path());
    let guide = read_guide(dir.path()).unwrap();
    assert!(guide.pages[2].choices[0].clip.is_some(), "the clip is read");
    let caps = captions::complete(&guide, &[]);
    let plan = timeline::plan(&guide, &caps, video::Length::Standard);
    let out = video::make(&guide, &caps, video::Length::Standard, &ffmpeg, |_, _| {}).unwrap();
    let (secs, h264) = mp4(&out);
    assert!(h264);
    assert!((secs - frames::frame_count(&plan) as f64 / frames::FPS as f64).abs() < 0.05, "{secs}");
}

#[test]
fn a_missing_encoder_is_an_error_not_a_hang() {
    let dir = tempfile::tempdir().unwrap();
    recording(dir.path());
    let guide = read_guide(dir.path()).unwrap();
    let caps = captions::complete(&guide, &[]);
    let err = video::make(&guide, &caps, video::Length::Standard, Path::new("/no/such/handoff-ffmpeg"), |_, _| {}).unwrap_err();
    assert!(err.to_string().contains("Could not start the video encoder"), "{err}");
    assert!(!dir.path().join("overview.mp4").exists());
}
