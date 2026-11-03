//! The human-readable guide.

use crate::{clicks_in, image_name, typed_in, ExportInput};
use handoff_analyze::duration::{humanize_ms, summary_line};
use std::collections::BTreeMap;

pub(crate) fn shortcuts_in(input: &ExportInput, start: i64, end: i64) -> Vec<String> {
    let mut seen = Vec::new();
    for e in &input.events {
        if e.kind == "shortcut" && e.ts >= start && e.ts <= end {
            if let Some(k) = &e.keys {
                if !seen.contains(k) {
                    seen.push(k.clone());
                }
            }
        }
    }
    seen
}

pub fn guide(input: &ExportInput) -> String {
    let mut md = input.brand.md_logo();
    md.push_str(&format!("# {}\n\n", input.task.name));

    match &input.stats {
        Some(s) => md.push_str(&format!("**{}.**\n\n", capitalise(&summary_line(s)))),
        None => {
            if let Some(ms) = input.run.active_ms() {
                md.push_str(&format!("**This run took {}.**\n\n", humanize_ms(ms)));
            }
        }
    }
    if let Some(summary) = input.run.summary.as_deref().filter(|s| !s.trim().is_empty()) {
        md.push_str(summary.trim());
        md.push_str("\n\n");
    }
    let date = chrono::DateTime::from_timestamp_millis(input.run.started_at)
        .map(|d| d.format("%-d %B %Y").to_string())
        .unwrap_or_default();
    md.push_str(&format!(
        "Recorded {date} {}: {}, {}.\n\n",
        input.brand.credit(),
        plural(input.steps.len(), "step"),
        plural(input.frames.len(), "screenshot")
    ));

    if !input.run.prerequisites.is_empty() {
        md.push_str("## Before you start\n\n");
        for p in &input.run.prerequisites {
            md.push_str(&format!("- {p}\n"));
        }
        md.push('\n');
    }

    md.push_str("## Steps\n\n");
    for step in &input.steps {
        let dur = humanize_ms(step.ended_at - step.started_at);
        md.push_str(&format!("### {}. {} ({dur})\n\n", step.idx + 1, step.title));
        if !step.description.trim().is_empty() {
            md.push_str(step.description.trim());
            md.push_str("\n\n");
        }
        for note in crate::notes_for(input, step) {
            md.push_str(&format!("> **Why:** {}\n\n", note.trim()));
        }
        if step.frame_id.is_some() {
            md.push_str(&format!(
                "![Step {}]({})\n\n",
                step.idx + 1,
                image_name(step.idx)
            ));
            if !crate::clip_frames(input, step).is_empty() {
                md.push_str(&format!("![Step {}, as it moves]({})\n\n", step.idx + 1, crate::clip_name(step.idx)));
            }
        }
        let mut facts = Vec::new();
        if !step.app.is_empty() {
            facts.push(format!("Where: {}", step.app));
        }
        for s in crate::scrolls_in(&input.events, step.started_at, step.ended_at) {
            facts.push(s.line());
        }
        let clicks = clicks_in(&input.events, step.started_at, step.ended_at).len();
        if clicks > 0 {
            facts.push(format!(
                "{clicks} click{} ({})",
                if clicks == 1 { "" } else { "s" },
                input.brand.marked()
            ));
        }
        let shortcuts = shortcuts_in(input, step.started_at, step.ended_at);
        if !shortcuts.is_empty() {
            facts.push(format!("Shortcuts: {}", shortcuts.join(", ")));
        }
        if input.include_typed {
            let typed = typed_in(input, step.started_at, step.ended_at);
            if !typed.is_empty() {
                facts.push(format!("Typed: {}", typed.join(" | ")));
            }
        }
        if !facts.is_empty() {
            md.push_str(&format!("*{}*\n\n", facts.join(" · ")));
        }
    }

    let mut apps: BTreeMap<&str, usize> = BTreeMap::new();
    for f in &input.frames {
        if !f.app.is_empty() {
            *apps.entry(f.app.as_str()).or_default() += 1;
        }
    }
    if !apps.is_empty() {
        md.push_str("## Apps used\n\n");
        for (app, n) in apps {
            md.push_str(&format!("- {app} ({n} screenshots)\n"));
        }
        md.push('\n');
    }
    md
}

pub(crate) fn plural(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

pub(crate) fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    #[test]
    fn guide_contains_the_expected_sections() {
        let input = fixture::input(std::path::PathBuf::from("/nonexistent"));
        let md = guide(&input);
        assert!(md.starts_with("# Pay supplier invoices\n\n**Usually takes 9 min (8 min to 12 min), 3 runs.**"));
        assert!(md.contains("Pays the month's supplier invoices"));
        assert!(md.contains("## Before you start\n\n- Portal login"));
        assert!(md.contains("### 1. Open the supplier portal (2 min)"));
        assert!(md.contains("Go to the portal and log in."));
        assert!(md.contains("![Step 1](images/step-01.webp)"));
        assert!(md.contains("*Where: Safari · 1 click (marked in red)*"));
        assert!(md.contains("### 2. Approve each invoice (8 min)"));
        assert!(md.contains("Typed: acme"));
        assert!(md.contains("## Apps used\n\n- Safari (2 screenshots)"));
    }

    #[test]
    fn typed_text_is_omitted_when_not_included() {
        let mut input = fixture::input(std::path::PathBuf::from("/nonexistent"));
        input.include_typed = false;
        input.stats = None;
        let md = guide(&input);
        assert!(!md.contains("Typed:"));
        assert!(md.contains("**This run took 9 min.**"));
    }
}
