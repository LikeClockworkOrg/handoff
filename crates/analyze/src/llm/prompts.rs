use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const STEP_SYSTEM: &str = "You write handover instructions for an office task from what was \
captured on screen. You get the app and window in front, how many clicks happened, the keyboard \
shortcuts used, optionally the text typed, and text read off the screen before and after the \
step. Reply with JSON only: {\"title\": \"...\", \"detail\": \"...\", \"inputs\": [\"...\"]}. \
The title is one imperative sentence of at most 12 words that says what the person did (for \
example \"Open the March invoice in the supplier portal\"). The detail is one or two short \
sentences a new colleague can follow. inputs lists values the person entered or chose, taken \
only from the typed text or screen text; leave it empty when unsure. Never invent names, \
numbers or buttons that are not in the material. Write in plain English without markdown.";

pub const SUMMARY_SYSTEM: &str = "You write the introduction of a handover guide for an office \
task. You get the task name and the list of steps. Reply with JSON only: {\"summary\": \"...\", \
\"prerequisites\": [\"...\"]}. The summary is two or three sentences saying what the task \
achieves and roughly how it goes. prerequisites lists accounts, systems, files or access the \
person needs before starting, taken only from the steps; leave it empty when nothing is \
evident. Plain English, no markdown.";

pub struct StepContext<'a> {
    pub idx: usize,
    pub total: usize,
    pub task: &'a str,
    pub app: &'a str,
    pub title: &'a str,
    pub clicks: usize,
    pub shortcuts: &'a [String],
    pub typed: Option<&'a str>,
    pub key_count: u32,
    pub duration_ms: i64,
    pub ocr_before: &'a str,
    pub ocr_after: &'a str,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StepDescription {
    pub title: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub inputs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GuideSummary {
    pub summary: String,
    #[serde(default)]
    pub prerequisites: Vec<String>,
}

/// Lines present in `after` but not in `before`, a cheap "what appeared" signal.
pub fn ocr_diff(before: &str, after: &str) -> String {
    let seen: HashSet<&str> = before.lines().map(str::trim).collect();
    after
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !seen.contains(l))
        .collect::<Vec<_>>()
        .join("\n")
}

fn clip(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars).collect();
        out.push_str(" […]");
        out
    }
}

pub fn step_user_prompt(ctx: &StepContext) -> String {
    let mut p = String::new();
    p.push_str(&format!(
        "Task: {}\nStep {} of {}. Took about {} seconds.\n",
        ctx.task,
        ctx.idx + 1,
        ctx.total,
        (ctx.duration_ms / 1000).max(1)
    ));
    p.push_str(&format!(
        "App in front: {}\nWindow title: {}\n",
        if ctx.app.is_empty() { "unknown" } else { ctx.app },
        if ctx.title.is_empty() { "unknown" } else { ctx.title }
    ));
    p.push_str(&format!("Clicks: {}\n", ctx.clicks));
    if !ctx.shortcuts.is_empty() {
        p.push_str(&format!("Shortcuts used: {}\n", ctx.shortcuts.join(", ")));
    }
    match ctx.typed {
        Some(t) if !t.trim().is_empty() => p.push_str(&format!("Text typed: {}\n", clip(t, 400))),
        _ if ctx.key_count > 0 => p.push_str(&format!(
            "Keys typed: {} (the text itself was not recorded)\n",
            ctx.key_count
        )),
        _ => {}
    }
    let diff = ocr_diff(ctx.ocr_before, ctx.ocr_after);
    if !diff.is_empty() {
        p.push_str(&format!("\nText that appeared on screen during the step:\n{}\n", clip(&diff, 1500)));
    }
    if !ctx.ocr_after.trim().is_empty() {
        p.push_str(&format!(
            "\nText on screen at the end of the step (excerpt):\n{}\n",
            clip(ctx.ocr_after, 600)
        ));
    }
    p.push_str("\nReply with the JSON object.");
    p
}

pub fn summary_user_prompt(task: &str, steps: &[(String, String)]) -> String {
    let mut p = format!("Task: {task}\nSteps:\n");
    for (i, (title, detail)) in steps.iter().enumerate() {
        p.push_str(&format!("{}. {title}", i + 1));
        if !detail.trim().is_empty() {
            p.push_str(&format!(" ({})", clip(detail, 160)));
        }
        p.push('\n');
    }
    p.push_str("\nReply with the JSON object.");
    p
}

fn tidy(s: &str) -> String {
    s.trim().trim_matches('"').trim_end_matches('.').trim().to_string()
}

/// Parse and tidy the model's step JSON; `None` when it is unusable.
pub fn parse_step(v: &serde_json::Value) -> Option<StepDescription> {
    let mut d: StepDescription = serde_json::from_value(v.clone()).ok()?;
    d.title = tidy(&d.title);
    if d.title.is_empty() {
        return None;
    }
    let words: Vec<&str> = d.title.split_whitespace().collect();
    if words.len() > 14 {
        d.title = words[..14].join(" ");
    }
    d.detail = d.detail.trim().to_string();
    d.inputs = d
        .inputs
        .into_iter()
        .map(|i| i.trim().to_string())
        .filter(|i| !i.is_empty())
        .collect();
    Some(d)
}

pub fn parse_summary(v: &serde_json::Value) -> Option<GuideSummary> {
    let mut s: GuideSummary = serde_json::from_value(v.clone()).ok()?;
    s.summary = s.summary.trim().to_string();
    if s.summary.is_empty() {
        return None;
    }
    s.prerequisites = s
        .prerequisites
        .into_iter()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_keeps_new_lines_only() {
        let d = ocr_diff("Inbox\nMarch invoice\n", "Inbox\nMarch invoice\nPay now\n  \n");
        assert_eq!(d, "Pay now");
    }

    #[test]
    fn prompt_mentions_everything_available() {
        let shortcuts = vec!["Cmd+S".to_string()];
        let ctx = StepContext {
            idx: 0,
            total: 3,
            task: "Pay invoices",
            app: "Safari",
            title: "Supplier portal",
            clicks: 2,
            shortcuts: &shortcuts,
            typed: None,
            key_count: 7,
            duration_ms: 12_400,
            ocr_before: "Login",
            ocr_after: "Login\nWelcome back",
        };
        let p = step_user_prompt(&ctx);
        assert!(p.contains("Step 1 of 3"));
        assert!(p.contains("Took about 12 seconds"));
        assert!(p.contains("Shortcuts used: Cmd+S"));
        assert!(p.contains("Keys typed: 7"));
        assert!(p.contains("Welcome back"));
        assert!(!p.contains("Text typed:"));
    }

    #[test]
    fn step_json_is_tidied() {
        let v = serde_json::json!({ "title": "\"Open the portal.\"", "detail": " Click Login. ", "inputs": [" acme ", ""] });
        let d = parse_step(&v).unwrap();
        assert_eq!(d.title, "Open the portal");
        assert_eq!(d.detail, "Click Login.");
        assert_eq!(d.inputs, vec!["acme"]);
        assert!(parse_step(&serde_json::json!({ "title": "  " })).is_none());
        assert!(parse_step(&serde_json::json!({ "nope": 1 })).is_none());
        let long = serde_json::json!({ "title": "a b c d e f g h i j k l m n o p q" });
        assert_eq!(parse_step(&long).unwrap().title.split_whitespace().count(), 14);
    }

    #[test]
    fn summary_json() {
        let v = serde_json::json!({ "summary": " Pays suppliers. ", "prerequisites": ["VPN", " "] });
        let s = parse_summary(&v).unwrap();
        assert_eq!(s.summary, "Pays suppliers.");
        assert_eq!(s.prerequisites, vec!["VPN"]);
        let p = summary_user_prompt("Pay", &[("Open".into(), "".into()), ("Pay".into(), "Click pay".into())]);
        assert!(p.contains("1. Open\n2. Pay (Click pay)"));
    }
}
