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

/// The stylesheet in a brand: today's exactly for the default brand, then the brand's colours
/// (its accent lightened for dark mode) and fonts (embedded, so the file stands alone).
pub(crate) fn style(brand: &crate::brand::Brand) -> String {
    use crate::brand::hex;
    let mut css = STYLE.to_string();
    let mut root = String::new();
    if let Some(c) = brand.text() {
        root.push_str(&format!("--text:{};", hex(c)));
    }
    if let Some(c) = brand.muted() {
        root.push_str(&format!("--muted:{};", hex(c)));
    }
    if let Some(c) = brand.accent() {
        root.push_str(&format!("--accent:{};", hex(c)));
    }
    if !root.is_empty() {
        css.push_str(&format!(":root {{ {root} }}\n"));
    }
    // In dark mode the brand's text colours, chosen for white paper, would be dark on dark: the
    // page keeps its own light text there, and the accent is lightened.
    let mut dark = String::new();
    if brand.text().is_some() {
        dark.push_str("--text:#eef0f3;");
    }
    if brand.muted().is_some() {
        dark.push_str("--muted:#a0a7b3;");
    }
    if let Some(c) = brand.dark_accent() {
        dark.push_str(&format!("--accent:{};", hex(c)));
    }
    if !dark.is_empty() {
        css.push_str(&format!("@media (prefers-color-scheme: dark) {{ :root {{ {dark} }} }}\n"));
    }
    let b64 = base64::engine::general_purpose::STANDARD;
    let stack = r#"-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,Helvetica,Arial,sans-serif"#;
    if let Some(bytes) = brand.body_font_bytes() {
        css.push_str(&format!("@font-face {{ font-family:\"BrandBody\"; src:url(data:font/ttf;base64,{}); }}\nbody {{ font-family:\"BrandBody\",{stack}; }}\n", b64.encode(bytes)));
        if let Some(bold) = brand.body_bold_font_bytes().filter(|b| *b != bytes) {
            css.push_str(&format!("@font-face {{ font-family:\"BrandBody\"; font-weight:bold; src:url(data:font/ttf;base64,{}); }}\n", b64.encode(bold)));
        }
    }
    if let Some(bytes) = brand.heading_font_bytes() {
        css.push_str(&format!("@font-face {{ font-family:\"BrandHeading\"; src:url(data:font/ttf;base64,{}); }}\nh1,h2,h3 {{ font-family:\"BrandHeading\",{stack}; }}\n", b64.encode(bytes)));
    }
    if brand.logo.is_some() {
        css.push_str("img.brand-logo { display:block; height:44px; width:auto; max-width:40%; border:none; border-radius:0; margin:0 0 16px; }\n");
    }
    css
}

/// The brand's logo at the top of a page, embedded, from the export's `images/logo.png`.
pub(crate) fn logo(brand: &crate::brand::Brand, export_dir: &Path) -> String {
    if brand.logo.is_none() {
        return String::new();
    }
    match std::fs::read(export_dir.join(crate::brand::LOGO)) {
        Ok(bytes) => format!(
            "<img class=\"brand-logo\" alt=\"{}\" src=\"data:image/png;base64,{}\">\n",
            esc(brand.organisation.as_deref().unwrap_or("Logo")),
            base64::engine::general_purpose::STANDARD.encode(bytes)
        ),
        Err(_) => String::new(),
    }
}

/// "Made with Handoff", after the brand's own footer line when it has one.
pub(crate) fn footer(brand: &crate::brand::Brand, rest: &str) -> String {
    format!("<footer>{}Made with Handoff.{rest}</footer>\n", esc(&brand.footer_lead()))
}

/// Build the HTML. `export_dir` is where `images/` was written so the files can be embedded.
pub fn guide(input: &ExportInput, export_dir: &Path) -> String {
    let mut h = String::new();
    h.push_str("<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">");
    h.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">");
    h.push_str(&format!("<title>{}</title><style>{}</style></head><body>\n", esc(&input.task.name), style(&input.brand)));
    h.push_str(&logo(&input.brand, export_dir));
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
        "<p class=\"muted\">Recorded {date} {}: {}, {}.</p>\n",
        esc(&input.brand.credit()),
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
            facts.push(format!("{clicks} click{} ({})", if clicks == 1 { "" } else { "s" }, input.brand.marked()));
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
    h.push_str("</ol>\n");
    h.push_str(&footer(&input.brand, " The same guide is in guide.md and playbook.json next to this file."));
    h.push_str("</body></html>\n");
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
