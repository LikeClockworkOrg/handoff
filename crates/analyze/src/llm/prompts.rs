use serde::{Deserialize, Serialize};
use std::collections::HashSet;

// The title example is a pattern with placeholders on purpose: small models copy a concrete
// example into every guide.
pub const STEP_SYSTEM: &str = "You write handover instructions for an office task from what was \
captured on screen. You get the app and window in front, how many clicks happened and the text \
under each click (the button or field that was clicked; trust it over the rest of the screen), the keyboard \
shortcuts used, optionally the text typed, and text read off the screen before and after the \
step. Reply with JSON only: {\"title\": \"...\", \"detail\": \"...\", \"inputs\": [\"...\"], \"part_of_task\": true}. \
The title is one instruction of at most 12 words, addressed to the reader, in the pattern \
\"<verb> <thing> in <app>\", where every name comes from the material. The detail is one or two \
short instructions a new colleague can follow. Write instructions (\"Open...\", \"Click...\", \
\"Save with Cmd+S\"), never a report about \"the person\" or \"the user\". inputs lists values \
entered or chosen, taken only from the typed text or screen text; leave it empty when unsure. \
Use only names, numbers, files and buttons that appear in the material. When the material does \
not say what was clicked, say where the work happened (the app and the window title) instead of \
guessing. part_of_task is false only when the step clearly has nothing to do with the task \
named (reading the news or the weather, personal mail, a game) and true otherwise, including \
when unsure. Notes from the person who did the task explain why they did things: they outrank \
the screen, and rules or conditions in them belong in the detail. Plain English, no markdown.";

pub const SUMMARY_SYSTEM: &str = "You write the introduction of a handover guide for an office \
task. You get the task name and the list of steps. Reply with JSON only: {\"summary\": \"...\", \
\"prerequisites\": [\"...\"]}. The summary is two or three sentences saying what the task \
achieves and roughly how it goes. prerequisites lists accounts, systems, files or access the \
person needs before starting, taken only from the steps; leave it empty when nothing is \
evident. Plain English, no markdown.";

pub const DETOUR_SYSTEM: &str = "You review the steps of a recorded office task and pick out \
detours: steps that have nothing to do with the task, such as reading the news or the weather, \
personal mail, social media or unrelated settings. Most steps belong to the task. A step that \
uses a tool for the task (a calculator for an amount on the invoice, a folder with the task's \
files) belongs. Steps the person wrote a note about belong. Reply with JSON only: \
{\"detours\": [step numbers]}, an empty list when every step belongs.";

pub const DETOUR_EACH_SYSTEM: &str = "You review the steps of a recorded office task. For every \
step decide whether it is part of the task or a detour: something done in passing that has \
nothing to do with the task, such as reading the news or the weather, personal or unrelated \
mail, reading unrelated documents or changing unrelated settings. A tool used for the task (a \
calculator for an amount, the folder with the task's files) is part of it, and so is a step \
with a note. Reply with JSON only: {\"steps\": [{\"n\": 1, \"part_of_task\": true}, ...]} \
with one entry for every step.";

/// Step indices (0-based) marked `part_of_task: false` in a per-step answer.
pub fn parse_detours_each(v: &serde_json::Value, steps: usize) -> Vec<usize> {
    let mut out: Vec<usize> = v["steps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["part_of_task"] == serde_json::Value::Bool(false))
        .filter_map(|e| e["n"].as_u64())
        .filter(|&n| n >= 1 && (n as usize) <= steps)
        .map(|n| n as usize - 1)
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Steps most judges call detours: two agreeing, or, when that would leave out more than two
/// thirds of the run (a judge being over-eager that day), all of them. Nothing when even
/// unanimity would: most of a recording is the task, though a distracted one can be half
/// detours.
pub fn pick_detours(judges: &[Vec<usize>], steps: usize) -> Vec<usize> {
    (2..=judges.len().max(2))
        .map(|need| vote_detours(judges, steps, need))
        .find(|picked| !picked.is_empty())
        .unwrap_or_default()
}

/// Combine judgements of which steps are detours: a step is one when at least `need` of the
/// judges say so. Each judge errs differently (one lists too few, one too many, the run's
/// shape misses repeat visits), so agreement is the signal. A result calling more than two
/// thirds of the steps detours is not trusted.
pub fn vote_detours(judges: &[Vec<usize>], steps: usize, need: usize) -> Vec<usize> {
    let picked: Vec<usize> = (0..steps)
        .filter(|i| judges.iter().filter(|j| j.contains(i)).count() >= need)
        .collect();
    if picked.len() * 3 > steps * 2 {
        Vec::new()
    } else {
        picked
    }
}

/// The run as one list, so the model judges each step against the whole task rather than on
/// its own (alone, a small model finds a link from any step to any task).
pub fn detour_user_prompt(task: &str, steps: &[(String, String, String)], noted: &[bool]) -> String {
    let mut p = format!("Task: {task}\nSteps (number. app, window: what happened):\n");
    for (i, (app, window, title)) in steps.iter().enumerate() {
        let note = if noted.get(i).copied().unwrap_or(false) { " [has a note]" } else { "" };
        p.push_str(&format!("{}. {}, {}: {}{note}\n", i + 1, app, clip(window, 80), clip(title, 120)));
    }
    p.push_str("\nReply with the JSON object.");
    p
}

/// Step indices (0-based) the model called detours. Out-of-range numbers are dropped.
pub fn parse_detours(v: &serde_json::Value, steps: usize) -> Vec<usize> {
    let mut out: Vec<usize> = v["detours"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| n.as_u64().or_else(|| n.as_str().and_then(|s| s.trim().parse().ok())))
        .filter(|&n| n >= 1 && (n as usize) <= steps)
        .map(|n| n as usize - 1)
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

pub struct StepContext<'a> {
    pub idx: usize,
    pub total: usize,
    pub task: &'a str,
    pub app: &'a str,
    pub title: &'a str,
    pub clicks: usize,
    /// Text under each click, in order, read from the screenshot taken just after it.
    pub clicked: &'a [String],
    pub shortcuts: &'a [String],
    pub typed: Option<&'a str>,
    pub key_count: u32,
    pub duration_ms: i64,
    pub ocr_before: &'a str,
    pub ocr_after: &'a str,
    /// Notes the person added about this part of the recording, typed or transcribed.
    pub notes: &'a [String],
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StepDescription {
    pub title: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub inputs: Vec<String>,
    /// The model's view of whether the step belongs to the task; `None` when it did not say.
    #[serde(default)]
    pub part_of_task: Option<bool>,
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
    let labels: Vec<String> = ctx
        .clicked
        .iter()
        .filter(|c| !c.trim().is_empty())
        .map(|c| format!("\"{}\"", c.trim()))
        .collect();
    if !labels.is_empty() {
        p.push_str(&format!("Clicked on, in order (text under each click): {}\n", labels.join(", ")));
    }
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
    let notes: Vec<&str> = ctx.notes.iter().map(|n| n.trim()).filter(|n| !n.is_empty()).collect();
    if !notes.is_empty() {
        p.push_str("\nNotes from the person who did the task (they explain why):\n");
        for n in &notes {
            p.push_str(&format!("- {}\n", clip(n, 600)));
        }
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
    summary_user_prompt_with_notes(task, steps, &[])
}

/// The summary prompt, with the person's notes about the whole task.
pub fn summary_user_prompt_with_notes(task: &str, steps: &[(String, String)], notes: &[String]) -> String {
    let mut p = format!("Task: {task}\nSteps:\n");
    for (i, (title, detail)) in steps.iter().enumerate() {
        p.push_str(&format!("{}. {title}", i + 1));
        if !detail.trim().is_empty() {
            p.push_str(&format!(" ({})", clip(detail, 160)));
        }
        p.push('\n');
    }
    let notes: Vec<&str> = notes.iter().map(|n| n.trim()).filter(|n| !n.is_empty()).collect();
    if !notes.is_empty() {
        p.push_str("\nNotes from the person who did the task:\n");
        for n in notes {
            p.push_str(&format!("- {}\n", clip(n, 400)));
        }
    }
    p.push_str("\nReply with the JSON object.");
    p
}

fn tidy(s: &str) -> String {
    s.trim().trim_matches('"').trim_end_matches('.').trim().to_string()
}

/// Whether every specific thing the model wrote (capitalised words that do not start a sentence,
/// and numbers) appears in the material it was given. Small models invent plausible names and
/// figures; a step that names something the recording never showed is worse than a plain one.
pub fn grounded(d: &StepDescription, material: &str) -> bool {
    ungrounded(d, material).is_none()
}

/// The first specific word in the model's text that the material does not contain.
pub fn ungrounded(d: &StepDescription, material: &str) -> Option<String> {
    let known = material.to_lowercase();
    let tokens: Vec<&str> = known
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.chars().count() >= 4)
        .collect();
    let text = format!("{}. {}", d.title, d.detail);
    let mut sentence_start = true;
    for raw in text.split_whitespace() {
        let word: String = raw
            .trim_matches(|c: char| !c.is_alphanumeric() && c != '+' && c != '.' && c != '-')
            .trim_end_matches('.')
            .to_string();
        let ends_sentence = raw.ends_with('.') || raw.ends_with('!') || raw.ends_with('?') || raw.ends_with(':');
        let specific = word.chars().any(|c| c.is_ascii_digit())
            || (!sentence_start && word.chars().next().is_some_and(char::is_uppercase) && word.len() > 1);
        if specific && !known.contains(&word.to_lowercase()) && !ocr_variant(&word.to_lowercase(), &tokens) {
            return Some(word);
        }
        sentence_start = ends_sentence;
    }
    None
}

/// Whether `word` is in `tokens` as text recognition tends to damage it: a letter or two lost at
/// either end ("Octobe" for "October", "upplier" for "Supplier") or one letter misread. Numbers
/// get no such slack, since an invented figure is the costly mistake.
fn ocr_variant(word: &str, tokens: &[&str]) -> bool {
    let w: Vec<char> = word.chars().collect();
    if w.len() < 5 || w.iter().any(char::is_ascii_digit) {
        return false;
    }
    tokens.iter().any(|t| {
        let t: Vec<char> = t.chars().collect();
        let (short, long) = if t.len() <= w.len() { (&t, &w) } else { (&w, &t) };
        let close_in_length = short.len() * 4 >= long.len() * 3 && long.len() - short.len() <= 2;
        let trimmed = close_in_length && (long.starts_with(short) || long.ends_with(short));
        let one_misread = t.len() == w.len() && t.iter().zip(&w).filter(|(a, b)| a != b).count() == 1;
        trimmed || one_misread
    })
}

/// Everything the model was told about a step, for [`grounded`].
pub fn step_material(ctx: &StepContext) -> String {
    let mut m = vec![
        ctx.task.to_string(),
        ctx.app.to_string(),
        ctx.title.to_string(),
        ctx.ocr_before.to_string(),
        ctx.ocr_after.to_string(),
        ctx.shortcuts.join(" "),
        ctx.clicked.join("\n"),
        ctx.notes.join("\n"),
        // Words of the trade the instructions may use without them being on screen.
        "Cmd Ctrl Shift Option Alt Enter Return Tab Esc Escape".to_string(),
    ];
    if let Some(t) = ctx.typed {
        m.push(t.to_string());
    }
    m.join("\n")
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
            clicked: &["Approve invoice 1042".to_string(), "".to_string()],
            shortcuts: &shortcuts,
            typed: None,
            key_count: 7,
            duration_ms: 12_400,
            ocr_before: "Login",
            ocr_after: "Login\nWelcome back",
            notes: &["Only approve if the PO number matches".to_string()],
        };
        let p = step_user_prompt(&ctx);
        assert!(p.contains("Step 1 of 3"));
        assert!(p.contains("Took about 12 seconds"));
        assert!(p.contains("Shortcuts used: Cmd+S"));
        assert!(p.contains("Clicked on, in order (text under each click): \"Approve invoice 1042\"\n"));
        assert!(p.contains("Keys typed: 7"));
        assert!(p.contains("Welcome back"));
        assert!(p.contains("Notes from the person who did the task (they explain why):\n- Only approve if the PO number matches\n"));
        assert!(step_material(&ctx).contains("PO number"), "notes ground the reply");
        assert!(!p.contains("Text typed:"));
    }

    #[test]
    fn detour_prompt_lists_the_run_and_answers_are_checked() {
        let steps = vec![
            ("Safari".to_string(), "Morning Headlines".to_string(), "Read the headlines".to_string()),
            ("Safari".to_string(), "Supplier Portal".to_string(), "Approve invoice 1042".to_string()),
            ("TextEdit".to_string(), "notes.txt".to_string(), "Save the notes".to_string()),
            ("Safari".to_string(), "Weather - London".to_string(), "Check the forecast".to_string()),
        ];
        let p = detour_user_prompt("Monthly supplier invoices", &steps, &[false, false, true, false]);
        assert!(p.contains("1. Safari, Morning Headlines: Read the headlines\n"));
        assert!(p.contains("3. TextEdit, notes.txt: Save the notes [has a note]\n"));
        assert_eq!(parse_detours(&serde_json::json!({ "detours": [4, 1, 1, 9, "0"] }), 4), vec![0, 3]);
        assert_eq!(parse_detours(&serde_json::json!({ "detours": ["2"] }), 4), vec![1]);
        assert!(parse_detours(&serde_json::json!({ "nope": 1 }), 4).is_empty());
        let each = serde_json::json!({ "steps": [
            { "n": 1, "part_of_task": false }, { "n": 2, "part_of_task": true },
            { "n": 4, "part_of_task": false }, { "n": 7, "part_of_task": false }
        ] });
        assert_eq!(parse_detours_each(&each, 4), vec![0, 3]);
    }

    #[test]
    fn detours_need_agreement() {
        // The noisy-session case: list prompt, every-step prompt, run shape.
        let list = vec![0, 4, 7, 8, 12, 13];
        let each = vec![0, 3, 5, 7, 8, 9, 10, 12, 13];
        let shape = vec![1, 5, 7, 8, 12];
        assert_eq!(vote_detours(&[list, each, shape], 14, 2), vec![0, 5, 7, 8, 12, 13]);
        assert!(vote_detours(&[vec![0, 1, 2], vec![0, 1, 2]], 4, 2).is_empty(), "over two thirds: not trusted");
        assert_eq!(vote_detours(&[vec![0, 1], vec![0, 1]], 3, 2), vec![0, 1], "two of three is allowed");
        assert_eq!(vote_detours(&[vec![1]], 4, 1), vec![1]);
    }

    #[test]
    fn an_over_eager_vote_falls_back_to_unanimity() {
        // A day when two judges flag most of the run: two-of-three would leave out 10 of 14.
        let listed = vec![0, 1, 2, 4, 5, 6, 7, 8, 12, 13];
        let each = vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 12, 13];
        let shape = vec![1, 5, 7, 12];
        assert_eq!(vote_detours(&[listed.clone(), each.clone(), shape.clone()], 14, 2).len(), 0, "over two thirds");
        assert_eq!(pick_detours(&[listed, each, shape], 14), vec![1, 5, 7, 12]);
        // When two agreeing is within bounds, that is the answer.
        assert_eq!(pick_detours(&[vec![0, 2], vec![0, 3], vec![]], 10), vec![0]);
        // The noisy session's harder day: eight of fourteen agreed on is accepted.
        let listed = vec![0, 1, 4, 5, 7, 8, 12, 13];
        let each = vec![0, 1, 3, 4, 5, 7, 8, 9, 12, 13];
        assert_eq!(pick_detours(&[listed, each, vec![1, 5, 7, 12]], 14), vec![0, 1, 4, 5, 7, 8, 12, 13]);
        assert!(pick_detours(&[vec![], vec![], vec![]], 10).is_empty());
    }

    #[test]
    fn part_of_task_is_read_when_given() {
        let v = serde_json::json!({ "title": "Read the weather", "part_of_task": false });
        assert_eq!(parse_step(&v).unwrap().part_of_task, Some(false));
        let v = serde_json::json!({ "title": "Approve the invoice" });
        assert_eq!(parse_step(&v).unwrap().part_of_task, None);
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

    fn desc(title: &str, detail: &str) -> StepDescription {
        StepDescription { title: title.into(), detail: detail.into(), inputs: vec![], part_of_task: None }
    }

    #[test]
    fn invented_names_and_numbers_are_caught() {
        let material = "Monthly supplier invoices\nTextEdit\ninvoices-october.txt\nAcme Ltd 1042 approved\nCmd+S";
        assert!(grounded(&desc("Save invoices-october.txt in TextEdit", "Press Cmd+S."), material));
        assert!(grounded(&desc("Mark Acme Ltd 1042 as approved", "Type it on a new line."), material));
        assert!(!grounded(&desc("Open the March invoice in the supplier portal", ""), material), "March");
        assert!(!grounded(&desc("Edit invoice 2210 in TextEdit", ""), material), "2210");
        assert!(!grounded(&desc("Work in TextEdit", "Then open Excel."), material), "Excel");
        assert!(grounded(&desc("Open the file", "Then save it."), material), "sentence starts are fine");
    }

    #[test]
    fn words_damaged_by_text_recognition_still_count() {
        let material = "TextEdit\nupplier invoices, Octobe\nApprove invoce 1042";
        assert!(grounded(&desc("Note the October invoices in TextEdit", "Type Supplier invoices."), material));
        assert!(grounded(&desc("Approve the Invoice in TextEdit", ""), material), "one letter misread");
        assert!(!grounded(&desc("Note the November invoices in TextEdit", ""), material));
        assert!(!grounded(&desc("Approve invoice 1043 in TextEdit", ""), material), "numbers exact");
        assert!(!grounded(&desc("Work in TextEdit", "Then open Excel."), material), "short words exact");
    }

    #[test]
    fn example_in_system_prompt_is_not_content() {
        assert!(!STEP_SYSTEM.contains("March"));
        assert!(!STEP_SYSTEM.contains("supplier"));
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
