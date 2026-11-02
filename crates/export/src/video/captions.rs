//! The video's captions: up to seven words a step, written by the local model in one call from
//! the guide's own step text, checked here, and the step's title (shortened) wherever there is
//! no model or a caption fails its check (docs/plan-video.md, "Captions").

use crate::follow::Guide;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::Path;

pub const MAX_WORDS: usize = 7;
/// Captions are asked for in seven words; up to nine are taken, as models often go a word or two
/// over, and the band still fits them.
pub const ACCEPT_WORDS: usize = 9;
/// A step title standing in for a caption is cut after this many words; the band shrinks the
/// text to fit before that.
pub const MAX_TITLE_WORDS: usize = 12;
/// Steps per call to the model; longer guides take several.
pub const PER_CALL: usize = 40;

pub const SYSTEM: &str = "You write captions for a short video that shows the steps of an office \
task, one caption per step. Each caption is an instruction of at most seven words, starting with \
a verb, like \"Open the supplier portal\" or \"Export March invoices as CSV\". Use only what the \
step says: no names of people or companies, numbers, amounts or file names that are not in it, \
and nothing about how long it takes. Reply with JSON only: \
{\"captions\": [{\"step\": 1, \"text\": \"...\"}]}, one entry for every step you are given.";

/// The steps `from..to` of `guide` for the model: number, title and detail.
pub fn user_prompt(guide: &Guide, from: usize, to: usize) -> String {
    let steps: Vec<Value> = guide.pages[from..to]
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let s = p.choices.first()?;
            Some(json!({ "step": from + i + 1, "title": s.title, "detail": s.detail }))
        })
        .collect();
    format!("Task: {}\nSteps:\n{}", guide.title, serde_json::to_string_pretty(&steps).unwrap_or_default())
}

fn words(t: &str) -> Vec<String> {
    t.split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '’').filter(|w| !w.is_empty()).map(|w| w.to_lowercase()).collect()
}

/// A caption from the model, cleaned, if it passes: one line, at most seven words, and no
/// number or name that the step's own text does not have.
pub fn check(caption: &str, title: &str, detail: &str) -> Option<String> {
    let c = caption.trim().trim_matches(|ch: char| ch == '"' || ch == '“' || ch == '”').trim().trim_end_matches('.').trim();
    if c.is_empty() || c.contains('\n') || c.split_whitespace().count() > ACCEPT_WORDS {
        return None;
    }
    let source: HashSet<String> = words(&format!("{title} {detail}")).into_iter().collect();
    // Words with digits, and capitalised words after the first, must come from the step.
    for (i, raw) in c.split_whitespace().enumerate() {
        let w = words(raw).join("");
        if w.is_empty() {
            continue;
        }
        let digits = raw.chars().any(|ch| ch.is_ascii_digit());
        let name = i > 0 && raw.chars().next().is_some_and(char::is_uppercase);
        if (digits || name) && !words(raw).iter().all(|p| source.contains(p)) {
            return None;
        }
    }
    let mut out = c.to_string();
    if let Some(first) = out.get(..1) {
        out = first.to_uppercase() + &out[1..];
    }
    Some(out)
}

/// A step's title as a caption: whole up to twelve words, else cut at a word; no trailing full stop.
pub fn fallback(title: &str) -> String {
    let words: Vec<&str> = title.split_whitespace().collect();
    let cut = words.len() > MAX_TITLE_WORDS;
    let mut t = words[..words.len().min(MAX_TITLE_WORDS)].join(" ");
    t = t.trim_end_matches(['.', ',', ':', ';']).to_string();
    if cut {
        t.push('…');
    }
    t
}

/// The model's reply for steps `from..to`, checked: a caption for each step, `None` where the
/// reply has none or it fails.
pub fn parse(v: &Value, guide: &Guide, from: usize, to: usize) -> Vec<Option<String>> {
    let list = v["captions"].as_array().cloned().unwrap_or_default();
    (from..to)
        .map(|i| {
            let page = &guide.pages[i];
            let s = page.choices.first()?;
            let item = list.iter().find(|c| c["step"].as_u64() == Some(i as u64 + 1))?;
            check(item["text"].as_str()?, &s.title, &s.detail)
        })
        .collect()
}

/// Captions for every page, filling gaps (no model, or a failed caption) with the shortened title.
pub fn complete(guide: &Guide, from_model: &[Option<String>]) -> Vec<String> {
    guide
        .pages
        .iter()
        .enumerate()
        .map(|(i, p)| {
            from_model.get(i).cloned().flatten().unwrap_or_else(|| fallback(p.choices.first().map(|s| s.title.as_str()).unwrap_or("")))
        })
        .collect()
}

/// What `overview.json` keeps: the captions shown, and the step titles they were written for,
/// so a guide exported again with other steps gets new captions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Saved {
    pub captions: Vec<String>,
    pub titles: Vec<String>,
}

pub const FILE: &str = "overview.json";

fn titles(guide: &Guide) -> Vec<String> {
    guide.pages.iter().map(|p| p.choices.first().map(|s| s.title.clone()).unwrap_or_default()).collect()
}

/// The captions saved with the guide, if they still fit its steps.
pub fn load(dir: &Path, guide: &Guide) -> Option<Vec<String>> {
    let saved: Saved = serde_json::from_str(&std::fs::read_to_string(dir.join(FILE)).ok()?).ok()?;
    (saved.titles == titles(guide)).then_some(saved.captions)
}

pub fn save(dir: &Path, guide: &Guide, captions: &[String]) -> anyhow::Result<()> {
    let saved = Saved { captions: captions.to_vec(), titles: titles(guide) };
    std::fs::write(dir.join(FILE), serde_json::to_string_pretty(&saved)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::follow::{FollowStep, Page};

    fn guide(titles: &[&str]) -> Guide {
        Guide {
            title: "Monthly supplier invoices".into(),
            dir: String::new(),
            prerequisites: Vec::new(),
            pages: titles
                .iter()
                .map(|t| Page {
                    kind: "core".into(),
                    condition: None,
                    how_often: None,
                    choices: vec![FollowStep {
                        title: t.to_string(),
                        detail: "In Safari, on the Acme supplier portal, invoice 1042.".into(),
                        app: "Safari".into(),
                        window_title: String::new(),
                        image: None,
                        notes: Vec::new(),
                        scrolls: Vec::new(),
                        targets: Vec::new(),
                        duration_ms: None,
                        clicks: Vec::new(),
                        clip: None,
                    }],
                })
                .collect(),
            pack: Vec::new(),
        }
    }

    #[test]
    fn captions_are_short_and_say_only_what_the_step_says() {
        let (t, d) = ("Open the supplier portal", "In Safari, on the Acme supplier portal, invoice 1042.");
        assert_eq!(check("open the Acme portal.", t, d).as_deref(), Some("Open the Acme portal"));
        assert_eq!(check("\"Approve invoice 1042\"", t, d).as_deref(), Some("Approve invoice 1042"));
        assert_eq!(check("Approve invoice 2077", t, d), None, "a number the step does not have");
        assert_eq!(check("Email Sarah the totals", t, d), None, "a name the step does not have");
        assert!(check("Check the menu stays open while Finder is front", t, d).is_none(), "a name the step does not have");
        assert!(check("Open the portal and check that every line is there", t, d).is_none(), "too long");
        assert_eq!(check("Open the portal and check every line is there", t, d).as_deref(), Some("Open the portal and check every line is there"));
        assert_eq!(check("  ", t, d), None);
    }

    #[test]
    fn titles_stand_in_for_missing_captions() {
        assert_eq!(fallback("Open the supplier portal."), "Open the supplier portal");
        assert_eq!(fallback("Copy the total from the summary row into the monthly spreadsheet"), "Copy the total from the summary row into the monthly spreadsheet");
        assert_eq!(
            fallback("Copy the total from the summary row into the monthly spreadsheet on the shared drive"),
            "Copy the total from the summary row into the monthly spreadsheet on…"
        );
        let g = guide(&["Open the supplier portal", "Download the invoices"]);
        let reply = json!({ "captions": [{ "step": 2, "text": "Download all invoices" }, { "step": 1, "text": "Phone Bob" }] });
        let parsed = parse(&reply, &g, 0, 2);
        assert_eq!(parsed, vec![None, Some("Download all invoices".to_string())]);
        assert_eq!(complete(&g, &parsed), vec!["Open the supplier portal", "Download all invoices"]);
        assert_eq!(complete(&g, &[]), vec!["Open the supplier portal", "Download the invoices"]);
    }

    #[test]
    fn the_prompt_has_the_steps_text_only() {
        let g = guide(&["Open the supplier portal", "Download the invoices"]);
        let p = user_prompt(&g, 1, 2);
        assert!(p.contains("\"step\": 2") && p.contains("Download the invoices") && !p.contains("Open the supplier portal"));
    }

    #[test]
    fn saved_captions_are_used_only_for_the_same_steps() {
        let dir = tempfile::tempdir().unwrap();
        let g = guide(&["Open the supplier portal", "Download the invoices"]);
        save(dir.path(), &g, &["Open the portal".into(), "Get the invoices".into()]).unwrap();
        assert_eq!(load(dir.path(), &g), Some(vec!["Open the portal".to_string(), "Get the invoices".to_string()]));
        assert_eq!(load(dir.path(), &guide(&["Open the supplier portal"])), None);
    }
}
