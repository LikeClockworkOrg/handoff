//! The machine-readable playbook (see docs/playbook-schema.json).

use crate::{clicks_in, image_name, ExportInput};
use serde_json::{json, Value};

pub const SCHEMA_VERSION: u32 = 1;

pub fn playbook(input: &ExportInput) -> Value {
    let start = input.run.started_at;
    let steps: Vec<Value> = input
        .steps
        .iter()
        .map(|s| {
            let frame = s.frame_id.and_then(|id| input.frames.iter().find(|f| f.id == id));
            // A crop the person made: image positions move with it, and the area shrinks.
            let crop = s.markup.as_ref().and_then(|m| m.crop);
            let clicks: Vec<Value> = clicks_in(&input.events, s.started_at, s.ended_at)
                .iter()
                .map(|e| {
                    let image_point = frame.and_then(|f| f.to_image_point(e.x?, e.y?)).and_then(|(x, y)| match crop {
                        Some(c) => {
                            let (x, y) = (x - c.x as i32, y - c.y as i32);
                            (x >= 0 && y >= 0 && x < c.w as i32 && y < c.h as i32).then_some((x, y))
                        }
                        None => Some((x, y)),
                    });
                    json!({
                        "offset_ms": e.ts - start,
                        "button": e.button,
                        "target": crate::click_target(e),
                        "screen": { "x": e.x, "y": e.y },
                        "image": image_point.map(|(x, y)| json!({ "x": x, "y": y })),
                    })
                })
                .collect();
            let mut shortcuts = Vec::new();
            let mut typed = Vec::new();
            for e in &input.events {
                if e.ts < s.started_at || e.ts > s.ended_at {
                    continue;
                }
                match e.kind.as_str() {
                    "shortcut" => {
                        if let Some(k) = &e.keys {
                            shortcuts.push(k.clone());
                        }
                    }
                    _ => {}
                }
            }
            if input.include_typed {
                typed = crate::typed_in(input, s.started_at, s.ended_at);
            }
            let window_title = frame.map(|f| f.window_title.clone()).unwrap_or_default();
            json!({
                "index": s.idx + 1,
                "title": s.title,
                "detail": s.description,
                "app": s.app,
                "window_title": window_title,
                "offset_ms": s.started_at - start,
                "duration_ms": s.ended_at - s.started_at,
                "image": s.frame_id.map(|_| image_name(s.idx)),
                "clip": (!crate::clip_frames(input, s).is_empty()).then(|| crate::clip_name(s.idx)),
                "image_area": frame.map(|f| match crop {
                    Some(c) => {
                        // Screen points per image pixel.
                        let (sx, sy) = (f.mon_w as f64 / f.w.max(1) as f64, f.mon_h as f64 / f.h.max(1) as f64);
                        json!({
                            "x": f.mon_x + (c.x as f64 * sx).round() as i32,
                            "y": f.mon_y + (c.y as f64 * sy).round() as i32,
                            "w": (c.w as f64 * sx).round() as i64,
                            "h": (c.h as f64 * sy).round() as i64,
                        })
                    }
                    None => json!({ "x": f.mon_x, "y": f.mon_y, "w": f.mon_w, "h": f.mon_h }),
                }),
                "scrolls": crate::scrolls_in(&input.events, s.started_at, s.ended_at),
                "clicks": clicks,
                "shortcuts": shortcuts,
                "typed": typed,
                "screen_text": frame.and_then(crate::screen_text),
                "notes": crate::notes_for(input, s),
                "user_edited": s.user_edited,
            })
        })
        .collect();

    let events: Vec<Value> = input
        .events
        .iter()
        .filter(|e| input.include_typed || e.kind != "typed")
        .map(|e| {
            let payload = e
                .payload
                .as_deref()
                .and_then(|p| serde_json::from_str::<Value>(p).ok())
                .map(|mut v| {
                    // Typed text is exported once, joined and redacted per step (`typed`); a raw
                    // burst can hold a fragment of a secret that redaction cannot recognise.
                    if let Some(obj) = v.as_object_mut() {
                        obj.remove("text");
                    }
                    v
                });
            json!({
                "offset_ms": e.ts - start,
                "kind": e.kind,
                "app": e.app,
                "window_title": e.window_title,
                "x": e.x,
                "y": e.y,
                "button": e.button,
                "keys": e.keys,
                "payload": payload,
            })
        })
        .collect();

    json!({
        "schema_version": SCHEMA_VERSION,
        "generator": "handoff",
        "task": input.task.name,
        "summary": input.run.summary,
        "prerequisites": input.run.prerequisites,
        "usually_takes": input.stats.as_ref().map(|s| json!({
            "runs": s.count,
            "median_ms": s.median_ms,
            "min_ms": s.min_ms,
            "max_ms": s.max_ms,
            "p25_ms": s.p25_ms,
            "p75_ms": s.p75_ms,
        })),
        "run": {
            "started_at": input.run.started_at,
            "ended_at": input.run.ended_at,
            "active_ms": input.run.active_ms(),
            "paused_ms": input.run.paused_ms,
        },
        "steps": steps,
        "notes": input.notes.iter().map(|n| json!({
            "offset_ms": n.start_ts - start,
            "duration_ms": n.end_ts - n.start_ts,
            "text": n.text,
            "source": n.source,
        })).collect::<Vec<_>>(),
        "events": events,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    #[test]
    fn playbook_shape() {
        let input = fixture::input(std::path::PathBuf::from("/nonexistent"));
        let v = playbook(&input);
        assert_eq!(v["schema_version"], 1);
        assert_eq!(v["task"], "Pay supplier invoices");
        assert_eq!(v["usually_takes"]["runs"], 3);
        assert_eq!(v["run"]["active_ms"], 540_000);
        let steps = v["steps"].as_array().unwrap();
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0]["index"], 1);
        assert_eq!(steps[0]["image"], "images/step-01.webp");
        assert_eq!(steps[0]["image_area"], json!({ "x": 0, "y": 0, "w": 2000, "h": 1000 }));
        assert_eq!(steps[0]["clicks"][0]["image"]["x"], 100);
        assert_eq!(steps[0]["clicks"][0]["image"]["y"], 50);
        assert_eq!(steps[1]["typed"][0], "acme");
        assert_eq!(steps[1]["user_edited"], true);
        assert_eq!(steps[1]["notes"][0], "Only approve if the PO number matches");
        assert!(steps[0]["notes"].as_array().unwrap().is_empty());
        assert_eq!(v["notes"][0]["source"], "voice");
        assert_eq!(v["events"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn typed_events_dropped_when_excluded() {
        let mut input = fixture::input(std::path::PathBuf::from("/nonexistent"));
        input.include_typed = false;
        let v = playbook(&input);
        assert_eq!(v["events"].as_array().unwrap().len(), 2);
        assert!(v["steps"][1]["typed"].as_array().unwrap().is_empty());
    }
}
