//! The video's captions, one per step. A step title of up to seven words is the caption as it
//! is: titles are already short instructions, written by the model and checked by the person,
//! and a second rewrite only made them worse (a real run turned "Open invoices in Acme supplier
//! portal" into "Scroll down to Open invoices. Click button 'Open invoices'"). Longer titles are
//! shortened by the local model in one call, checked here, and the title itself (up to twelve
//! words) stands in wherever there is no model or a caption fails (docs/plan-video.md).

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

pub const SYSTEM: &str = "You shorten the step titles of an office task's guide into captions \
for a short video. For each step you are given, write one instruction of at most seven words that \
keeps the title's meaning, starting with a verb, like \"Open the supplier portal\" or \"Export \
March invoices as CSV\". One sentence, no quotation marks. Use only what the title says: no \
names, numbers, amounts or file names that are not in it, nothing it does not say, and nothing \
about how long it takes. Reply with JSON only: {\"captions\": [{\"step\": 1, \"text\": \"...\"}]}, \
one entry for every step you are given.";

fn title_of(guide: &Guide, i: usize) -> &str {
    guide.pages[i].choices.first().map(|s| s.title.as_str()).unwrap_or("")
}

/// The pages whose titles are too long to be captions as they are: the ones for the model.
pub fn to_shorten(guide: &Guide) -> Vec<usize> {
    (0..guide.pages.len()).filter(|&i| title_of(guide, i).split_whitespace().count() > MAX_WORDS).collect()
}

/// The steps `pages` of `guide` for the model: number and title.
pub fn user_prompt(guide: &Guide, pages: &[usize]) -> String {
    let steps: Vec<Value> = pages.iter().map(|&i| json!({ "step": i + 1, "title": title_of(guide, i) })).collect();
    format!("Task: {}\nSteps:\n{}", guide.title, serde_json::to_string_pretty(&steps).unwrap_or_default())
}

fn words(t: &str) -> Vec<String> {
    t.split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '’').filter(|w| !w.is_empty()).map(|w| w.to_lowercase()).collect()
}

/// A caption from the model, cleaned, if it passes: one sentence on one line, at most nine
/// words, and no number or name that the step's own text does not have. Quotation marks around
/// words are dropped.
pub fn check(caption: &str, title: &str, detail: &str) -> Option<String> {
    const QUOTES: [char; 6] = ['"', '“', '”', '\'', '‘', '’'];
    let c = caption.trim().trim_end_matches('.').trim();
    if c.is_empty() || c.contains('\n') || c.contains(';') || [". ", "? ", "! "].iter().any(|s| c.contains(s)) {
        return None;
    }
    let c = c.split_whitespace().map(|w| w.trim_matches(QUOTES)).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let c = c.as_str();
    if c.is_empty() || c.split_whitespace().count() > ACCEPT_WORDS {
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

/// The model's reply for `pages`, checked: each page with its caption, `None` where the reply
/// has none or it fails.
pub fn parse(v: &Value, guide: &Guide, pages: &[usize]) -> Vec<(usize, Option<String>)> {
    let list = v["captions"].as_array().cloned().unwrap_or_default();
    pages
        .iter()
        .map(|&i| {
            let caption = guide.pages[i].choices.first().and_then(|s| {
                let item = list.iter().find(|c| c["step"].as_u64() == Some(i as u64 + 1))?;
                check(item["text"].as_str()?, &s.title, &s.detail)
            });
            (i, caption)
        })
        .collect()
}

/// Captions for every page: the model's where it shortened a title, else the title itself (cut at
/// twelve words). `from_model` is indexed by page and may be shorter than the guide.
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
    /// The length the video was made at; Make again keeps it.
    #[serde(default)]
    pub length: super::Length,
}

pub const FILE: &str = "overview.json";

fn titles(guide: &Guide) -> Vec<String> {
    guide.pages.iter().map(|p| p.choices.first().map(|s| s.title.clone()).unwrap_or_default()).collect()
}

/// The captions saved with the guide, if they still fit its steps.
pub fn load(dir: &Path, guide: &Guide) -> Option<Vec<String>> {
    saved(dir, guide).map(|s| s.captions)
}

/// What `overview.json` holds, if it still fits the guide's steps.
pub fn saved(dir: &Path, guide: &Guide) -> Option<Saved> {
    let saved: Saved = serde_json::from_str(&std::fs::read_to_string(dir.join(FILE)).ok()?).ok()?;
    (saved.titles == titles(guide)).then_some(saved)
}

pub fn save(dir: &Path, guide: &Guide, captions: &[String], length: super::Length) -> anyhow::Result<()> {
    let saved = Saved { captions: captions.to_vec(), titles: titles(guide), length };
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
            brand: Default::default(),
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
        assert_eq!(check("Scroll down to Open invoices. Click button 'Open invoices'", t, d), None, "two sentences");
        assert_eq!(check("Open the 'Acme' supplier portal", t, d).as_deref(), Some("Open the Acme supplier portal"));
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
        let parsed = parse(&reply, &g, &[0, 1]);
        assert_eq!(parsed, vec![(0, None), (1, Some("Download all invoices".to_string()))]);
        let by_page: Vec<Option<String>> = parsed.into_iter().map(|(_, c)| c).collect();
        assert_eq!(complete(&g, &by_page), vec!["Open the supplier portal", "Download all invoices"]);
        assert_eq!(complete(&g, &[]), vec!["Open the supplier portal", "Download the invoices"]);
    }

    #[test]
    fn only_long_titles_go_to_the_model() {
        let g = guide(&["Open invoices in Acme supplier portal", "Copy the total from the summary row into the monthly spreadsheet"]);
        assert_eq!(to_shorten(&g), vec![1]);
        let p = user_prompt(&g, &to_shorten(&g));
        assert!(p.contains("\"step\": 2") && p.contains("monthly spreadsheet") && !p.contains("Open invoices"));
        assert!(!p.contains("invoice 1042"), "the detail stays out: {p}");
    }

    #[test]
    fn saved_captions_are_used_only_for_the_same_steps() {
        let dir = tempfile::tempdir().unwrap();
        let g = guide(&["Open the supplier portal", "Download the invoices"]);
        save(dir.path(), &g, &["Open the portal".into(), "Get the invoices".into()], super::super::Length::Short).unwrap();
        assert_eq!(saved(dir.path(), &g).unwrap().length, super::super::Length::Short);
        assert_eq!(load(dir.path(), &g), Some(vec!["Open the portal".to_string(), "Get the invoices".to_string()]));
        assert_eq!(load(dir.path(), &guide(&["Open the supplier portal"])), None);
    }
}
