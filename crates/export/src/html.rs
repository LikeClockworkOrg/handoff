//! Single-file HTML guide with the screenshots embedded, for people who will not open Markdown.

use crate::{clicks_in, image_name, ExportInput};
use base64::Engine;
use handoff_analyze::duration::{humanize_ms, summary_line};
use std::path::Path;

pub(crate) fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub(crate) const STYLE: &str = r#"
:root { --text:#16181d; --muted:#5d6470; --line:#dde1e7; --bg:#fff; --accent:#1d4ed8; }
@media (prefers-color-scheme: dark) { :root { --text:#eef0f3; --muted:#a0a7b3; --line:#353a44; --bg:#15171c; --accent:#60a5fa; } }
body { font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,Helvetica,Arial,sans-serif; color:var(--text); background:var(--bg); max-width:860px; margin:0 auto; padding:24px 16px; line-height:1.5; }
h1 { font-size:28px; margin:0 0 8px; } h2 { font-size:20px; margin:32px 0 12px; } h3 { font-size:17px; margin:0 0 6px; }
.lead { font-size:18px; font-weight:600; } .muted { color:var(--muted); }
ol.steps { list-style:none; padding:0; counter-reset:s; } ol.steps > li { counter-increment:s; border-top:1px solid var(--line); padding:20px 0; }
.note { background:color-mix(in srgb, var(--accent) 9%, transparent); border-radius:8px; padding:8px 12px; margin:8px 0; }
ol.steps > li h3::before { content:counter(s) ". "; color:var(--accent); }
img { max-width:100%; border:1px solid var(--line); border-radius:8px; margin:10px 0; }
.facts { font-size:14px; color:var(--muted); } ul.prereq { padding-left:20px; }
footer { margin-top:40px; font-size:13px; color:var(--muted); }
"#;

/// Build the HTML. `export_dir` is where `images/` was written so the files can be embedded.
pub fn guide(input: &ExportInput, export_dir: &Path) -> String {
    let mut h = String::new();
    h.push_str("<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">");
    h.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">");
    h.push_str(&format!("<title>{}</title><style>{STYLE}</style></head><body>\n", esc(&input.task.name)));
    h.push_str(&format!("<h1>{}</h1>\n", esc(&input.task.name)));
    match &input.stats {
        Some(s) => h.push_str(&format!("<p class=\"lead\">{}.</p>\n", esc(&crate::markdown::capitalise(&summary_line(s))))),
        None => {
            if let Some(ms) = input.run.active_ms() {
                h.push_str(&format!("<p class=\"lead\">This run took {}.</p>\n", humanize_ms(ms)));
            }
        }
    }
    if let Some(summary) = input.run.summary.as_deref().filter(|s| !s.trim().is_empty()) {
        h.push_str(&format!("<p>{}</p>\n", esc(summary.trim())));
    }
    let date = chrono::DateTime::from_timestamp_millis(input.run.started_at)
        .map(|d| d.format("%-d %B %Y").to_string())
        .unwrap_or_default();
    h.push_str(&format!(
        "<p class=\"muted\">Recorded {date} with Handoff: {}, {}.</p>\n",
        crate::markdown::plural(input.steps.len(), "step"),
        crate::markdown::plural(input.frames.len(), "screenshot")
    ));
    if !input.run.prerequisites.is_empty() {
        h.push_str("<h2>Before you start</h2>\n<ul class=\"prereq\">\n");
        for p in &input.run.prerequisites {
            h.push_str(&format!("<li>{}</li>\n", esc(p)));
        }
        h.push_str("</ul>\n");
    }
    h.push_str("<h2>Steps</h2>\n<ol class=\"steps\">\n");
    let b64 = base64::engine::general_purpose::STANDARD;
    for step in &input.steps {
        h.push_str("<li>\n");
        h.push_str(&format!(
            "<h3>{} <span class=\"muted\">({})</span></h3>\n",
            esc(&step.title),
            humanize_ms(step.ended_at - step.started_at)
        ));
        if !step.description.trim().is_empty() {
            h.push_str(&format!("<p>{}</p>\n", esc(step.description.trim())));
        }
        for note in crate::notes_for(input, step) {
            h.push_str(&format!("<p class=\"note\"><strong>Why:</strong> {}</p>\n", esc(note.trim())));
        }
        if step.frame_id.is_some() {
            let path = export_dir.join(image_name(step.idx));
            if let Ok(bytes) = std::fs::read(&path) {
                h.push_str(&format!(
                    "<img alt=\"Step {}\" src=\"data:image/webp;base64,{}\">\n",
                    step.idx + 1,
                    b64.encode(bytes)
                ));
            }
            if let Ok(bytes) = std::fs::read(export_dir.join(crate::clip_name(step.idx))) {
                h.push_str(&format!(
                    "<img alt=\"Step {}, as it moves\" src=\"data:image/gif;base64,{}\">\n",
                    step.idx + 1,
                    b64.encode(bytes)
                ));
            }
        }
        let mut facts = Vec::new();
        if !step.app.is_empty() {
            facts.push(format!("Where: {}", esc(&step.app)));
        }
        for s in crate::scrolls_in(&input.events, step.started_at, step.ended_at) {
            facts.push(esc(&s.line()));
        }
        let clicks = clicks_in(&input.events, step.started_at, step.ended_at).len();
        if clicks > 0 {
            facts.push(format!("{clicks} click{} (marked in red)", if clicks == 1 { "" } else { "s" }));
        }
        let shortcuts = crate::markdown::shortcuts_in(input, step.started_at, step.ended_at);
        if !shortcuts.is_empty() {
            facts.push(format!("Shortcuts: {}", esc(&shortcuts.join(", "))));
        }
        if input.include_typed {
            let typed = crate::typed_in(input, step.started_at, step.ended_at);
            if !typed.is_empty() {
                facts.push(format!("Typed: {}", esc(&typed.join(" | "))));
            }
        }
        if !facts.is_empty() {
            h.push_str(&format!("<p class=\"facts\">{}</p>\n", facts.join(" · ")));
        }
        h.push_str("</li>\n");
    }
    h.push_str("</ol>\n<footer>Made with Handoff. The same guide is in guide.md and playbook.json next to this file.</footer>\n</body></html>\n");
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    #[test]
    fn html_has_steps_and_escapes() {
        let mut input = fixture::input(std::path::PathBuf::from("/nonexistent"));
        input.steps[0].title = "Open <portal> & log in".into();
        let html = guide(&input, Path::new("/nonexistent"));
        assert!(html.starts_with("<!doctype html>"));
        assert!(html.contains("<h1>Pay supplier invoices</h1>"));
        assert!(html.contains("Open &lt;portal&gt; &amp; log in"));
        assert!(html.contains("Typed: acme"));
        assert!(!html.contains("<img"), "no image files exist at /nonexistent");
    }
}
