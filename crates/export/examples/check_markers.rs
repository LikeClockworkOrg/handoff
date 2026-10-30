//! Checks the click markers in an exported guide against the clicks a test harness made.
//!
//! Used by `scripts/mac-e2e.sh`, but nothing in it is macOS-specific:
//!
//! ```sh
//! cargo run -p handoff-export --example check_markers -- <export-dir> <clicks.jsonl> <displays.json>
//! ```
//!
//! - `clicks.jsonl`: one object per synthetic click, `{"x":…, "y":…, "label":…, "rect":[x,y,w,h]}`,
//!   in global display points (top-left origin). `rect` is the clicked control's frame.
//! - `displays.json`: `[{"x":…, "y":…, "w":…, "h":…, "scale":…}]`, display bounds in the same space.
//!
//! For every click in `playbook.json` that Handoff placed on a step image it verifies that
//! 1. a marker pixel (RGB 220,38,38) is drawn at the image point,
//! 2. the recorded screen point is one the harness clicked, and
//! 3. the image point falls inside the clicked control, mapped onto the image through the
//!    part of the screen the image shows (`image_area`: the window, or the whole display).
//!
//! Prints one line per click and exits non-zero when any check fails.

use image::RgbaImage;
use serde::Deserialize;
use serde_json::Value;
use std::path::Path;
use std::process::ExitCode;

#[derive(Deserialize)]
struct HarnessClick {
    x: f64,
    y: f64,
    label: String,
    rect: Option<[f64; 4]>,
}

#[derive(Deserialize, Clone, Copy)]
struct Display {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
}

const MARKER: [u8; 3] = [220, 38, 38];
/// How far (points) a recorded click may sit from the harness click it is matched to.
const MATCH_TOLERANCE: f64 = 3.0;
/// How far (image pixels) the computed point may sit outside the control's mapped rectangle.
const RECT_TOLERANCE: f64 = 2.0;

fn is_marker(img: &RgbaImage, x: i64, y: i64) -> bool {
    if x < 0 || y < 0 || x >= img.width() as i64 || y >= img.height() as i64 {
        return false;
    }
    let p = img.get_pixel(x as u32, y as u32).0;
    (0..3).all(|c| (p[c] as i16 - MARKER[c] as i16).abs() <= 6)
}

/// The marker is a filled disc; require its centre pixel and the four pixels 3 px away.
fn marker_at(img: &RgbaImage, x: i64, y: i64) -> bool {
    [(0, 0), (3, 0), (-3, 0), (0, 3), (0, -3)]
        .iter()
        .all(|(dx, dy)| is_marker(img, x + dx, y + dy))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 4 {
        eprintln!("usage: check_markers <export-dir> <clicks.jsonl> <displays.json>");
        return ExitCode::from(2);
    }
    match run(Path::new(&args[1]), Path::new(&args[2]), Path::new(&args[3])) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("check_markers: {e:#}");
            ExitCode::from(2)
        }
    }
}

fn run(export: &Path, clicks_path: &Path, displays_path: &Path) -> anyhow::Result<bool> {
    let playbook: Value = serde_json::from_str(&std::fs::read_to_string(export.join("playbook.json"))?)?;
    let harness: Vec<HarnessClick> = std::fs::read_to_string(clicks_path)?
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    let displays: Vec<Display> = serde_json::from_str(&std::fs::read_to_string(displays_path)?)?;

    let mut ok = true;
    let mut checked = 0;
    let mut scales_checked: Vec<f64> = Vec::new();
    for step in playbook["steps"].as_array().into_iter().flatten() {
        let Some(image_name) = step["image"].as_str() else { continue };
        let img = image::open(export.join(image_name))?.to_rgba8();
        for click in step["clicks"].as_array().into_iter().flatten() {
            let (Some(sx), Some(sy)) = (click["screen"]["x"].as_f64(), click["screen"]["y"].as_f64()) else {
                continue;
            };
            let Some(point) = click["image"].as_object() else {
                println!("skip  {image_name} screen ({sx},{sy}): on another display than the step image");
                continue;
            };
            let (ix, iy) = (point["x"].as_i64().unwrap_or(-1), point["y"].as_i64().unwrap_or(-1));
            checked += 1;
            let mut problems = Vec::new();

            if !marker_at(&img, ix, iy) {
                problems.push(format!("no marker at image ({ix},{iy})"));
            }

            let matched = harness
                .iter()
                .filter(|h| (h.x - sx).abs() <= MATCH_TOLERANCE && (h.y - sy).abs() <= MATCH_TOLERANCE)
                .min_by(|a, b| {
                    let da = (a.x - sx).hypot(a.y - sy);
                    let db = (b.x - sx).hypot(b.y - sy);
                    da.total_cmp(&db)
                });
            let display = displays
                .iter()
                .find(|d| sx >= d.x && sx < d.x + d.w && sy >= d.y && sy < d.y + d.h)
                .copied();
            let label = matched.map(|h| h.label.as_str()).unwrap_or("?");
            match (matched, display) {
                (None, _) => problems.push(format!("screen ({sx},{sy}) matches no harness click")),
                (_, None) => problems.push(format!("screen ({sx},{sy}) is on no display")),
                (Some(h), Some(d)) => {
                    // The step image covers `image_area` (the window, or display `d` in older
                    // exports); its pixels per point.
                    let (ax, ay, aw) = step["image_area"]
                        .as_object()
                        .and_then(|a| Some((a["x"].as_f64()?, a["y"].as_f64()?, a["w"].as_f64()?)))
                        .unwrap_or((d.x, d.y, d.w));
                    let k = img.width() as f64 / aw;
                    let ex = (sx - ax) * k;
                    let ey = (sy - ay) * k;
                    if (ex - ix as f64).abs() > 2.0 || (ey - iy as f64).abs() > 2.0 {
                        problems.push(format!(
                            "image point ({ix},{iy}) but display mapping gives ({ex:.0},{ey:.0})"
                        ));
                    }
                    if let Some([rx, ry, rw, rh]) = h.rect {
                        let (x0, y0) = ((rx - ax) * k, (ry - ay) * k);
                        let (x1, y1) = (x0 + rw * k, y0 + rh * k);
                        let t = RECT_TOLERANCE;
                        let inside = (ix as f64) >= x0 - t
                            && (ix as f64) <= x1 + t
                            && (iy as f64) >= y0 - t
                            && (iy as f64) <= y1 + t;
                        if !inside {
                            problems.push(format!(
                                "marker ({ix},{iy}) outside control '{}' at ({x0:.0},{y0:.0})-({x1:.0},{y1:.0})",
                                h.label
                            ));
                        }
                    }
                    if !scales_checked.contains(&d.scale) {
                        scales_checked.push(d.scale);
                    }
                }
            }

            if problems.is_empty() {
                println!("ok    {image_name} '{label}' screen ({sx},{sy}) -> image ({ix},{iy})");
            } else {
                ok = false;
                println!("FAIL  {image_name} '{label}' screen ({sx},{sy}): {}", problems.join("; "));
            }
        }
    }
    if checked == 0 {
        println!("FAIL  no click was placed on any step image");
        ok = false;
    }
    let scales: Vec<String> = scales_checked.iter().map(|s| format!("{s}x")).collect();
    println!(
        "{checked} markers checked on display scale(s) {}",
        if scales.is_empty() { "none".into() } else { scales.join(", ") }
    );
    Ok(ok)
}
