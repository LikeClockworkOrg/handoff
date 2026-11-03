//! Following an exported guide: reading it back from its folder, and telling when the person
//! following it has done a step.
//!
//! A guide is read from what any export writes (`playbook.json` and `images/`), so it can be
//! followed on another computer than the one it was recorded on, without the recordings. A
//! handover pack is read as its list of guides.

use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;
use std::path::Path;

/// A guide, ready to follow: its pages, in order.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Guide {
    pub title: String,
    pub dir: String,
    pub prerequisites: Vec<String>,
    pub pages: Vec<Page>,
    /// For a handover pack: the guides in it, to pick one. Pages are then empty.
    pub pack: Vec<PackEntry>,
    /// The brand it was exported in, for the Follow window: accent and logo only.
    pub brand: GuideBrand,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct GuideBrand {
    /// "#RRGGBB".
    pub accent: Option<String>,
    /// Absolute path of the logo.
    pub logo: Option<String>,
    /// Whose logo it is, for its alternative text.
    pub organisation: Option<String>,
}

fn guide_brand(dir: &Path) -> GuideBrand {
    let b = crate::brand::Brand::read_from(dir);
    GuideBrand { accent: b.accent().map(crate::brand::hex), logo: b.logo_path().map(|p| p.display().to_string()), organisation: b.organisation.clone() }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PackEntry {
    pub name: String,
    pub dir: String,
}

/// One place in the guide: a step, or several when recordings went different ways here.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Page {
    /// "core", "conditional" (done only sometimes) or "alternatives" (one of `choices`).
    pub kind: String,
    /// For a conditional step: when it is done, as the recorder said; `None` when not known.
    pub condition: Option<String>,
    /// "in 2 of 5 recordings", for steps not in every one.
    pub how_often: Option<String>,
    pub choices: Vec<FollowStep>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FollowStep {
    pub title: String,
    pub detail: String,
    pub app: String,
    pub window_title: String,
    /// Absolute path of the step's screenshot, clicks marked.
    pub image: Option<String>,
    pub notes: Vec<String>,
    /// "Scroll down to “Confirm payment”".
    pub scrolls: Vec<String>,
    /// Names of the controls clicked in the step.
    pub targets: Vec<String>,
    /// How long the step took when recorded (usually, for a procedure).
    pub duration_ms: Option<i64>,
    /// Where the clicks were, in the screenshot's pixels (for the video overview's camera).
    pub clicks: Vec<[f32; 2]>,
    /// Absolute path of the step's short clip (an animated GIF), when it has one.
    pub clip: Option<String>,
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().trim().to_string()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().map(s).filter(|x| !x.is_empty()).collect()).unwrap_or_default()
}

/// The clicks' points on the screenshot, from a step's `clicks` list.
fn click_points(v: &Value) -> Vec<[f32; 2]> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|c| Some([c["image"]["x"].as_f64()? as f32, c["image"]["y"].as_f64()? as f32]))
                .collect()
        })
        .unwrap_or_default()
}

fn image(dir: &Path, v: &Value) -> Option<String> {
    let rel = v.as_str()?;
    let p = dir.join(rel);
    p.exists().then(|| p.display().to_string())
}

/// Read the guide in `dir`: a guide or procedure export (its `playbook.json`) or a handover
/// pack (its `pack.json`). `dir` may also be the playbook file itself.
pub fn read_guide(dir: &Path) -> anyhow::Result<Guide> {
    let dir = if dir.is_file() { dir.parent().unwrap_or(dir) } else { dir };
    if dir.join("pack.json").exists() {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("pack.json"))?)?;
        let pack = v["tasks"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|t| PackEntry { name: s(&t["name"]), dir: dir.join(s(&t["folder"])).display().to_string() })
                    .filter(|e| Path::new(&e.dir).join("playbook.json").exists())
                    .collect()
            })
            .unwrap_or_default();
        return Ok(Guide { title: s(&v["title"]), dir: dir.display().to_string(), prerequisites: Vec::new(), pages: Vec::new(), pack, brand: guide_brand(dir) });
    }
    let path = dir.join("playbook.json");
    let v: Value = serde_json::from_str(
        &std::fs::read_to_string(&path).map_err(|_| anyhow::anyhow!("There is no guide in this folder: pick the folder a guide was exported to."))?,
    )?;
    let title = s(&v["task"]);
    let pages = if v["procedure"].is_object() {
        procedure_pages(dir, &v["procedure"])
    } else {
        v["steps"]
            .as_array()
            .map(|steps| {
                steps
                    .iter()
                    .map(|st| Page {
                        kind: "core".into(),
                        condition: None,
                        how_often: None,
                        choices: vec![FollowStep {
                            title: s(&st["title"]),
                            detail: s(&st["detail"]),
                            app: s(&st["app"]),
                            window_title: s(&st["window_title"]),
                            image: image(dir, &st["image"]),
                            notes: strings(&st["notes"]),
                            scrolls: st["scrolls"]
                                .as_array()
                                .map(|a| {
                                    a.iter()
                                        .map(|x| match x["to"].as_str() {
                                            Some(to) => format!("Scroll {} to “{}”", s(&x["direction"]), to),
                                            None => format!("Scroll {}", s(&x["direction"])),
                                        })
                                        .collect()
                                })
                                .unwrap_or_default(),
                            targets: st["clicks"]
                                .as_array()
                                .map(|a| a.iter().map(|c| s(&c["target"]["label"])).filter(|l| !l.is_empty()).collect())
                                .unwrap_or_default(),
                            duration_ms: st["duration_ms"].as_i64(),
                            clicks: click_points(&st["clicks"]),
                            clip: image(dir, &st["clip"]),
                        }],
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    if pages.is_empty() {
        anyhow::bail!("This guide has no steps.");
    }
    Ok(Guide { title, dir: dir.display().to_string(), prerequisites: strings(&v["prerequisites"]), pages, pack: Vec::new(), brand: guide_brand(dir) })
}

/// A procedure's steps as pages: alternatives of one group become one page of choices.
fn procedure_pages(dir: &Path, p: &Value) -> Vec<Page> {
    let of = p["of_runs"].as_u64().unwrap_or(0);
    let mut pages: Vec<Page> = Vec::new();
    let mut last_group: Option<i64> = None;
    for st in p["steps"].as_array().into_iter().flatten() {
        let kind = s(&st["kind"]);
        let n = st["occurs_in"].as_u64().unwrap_or(0);
        let step = FollowStep {
            title: s(&st["title"]),
            detail: s(&st["detail"]),
            app: s(&st["app"]),
            window_title: s(&st["window_title"]),
            image: image(dir, &st["image"]),
            notes: strings(&st["notes"]),
            scrolls: Vec::new(),
            targets: strings(&st["targets"]),
            duration_ms: st["median_ms"].as_i64(),
            clicks: click_points(&st["clicks"]),
            clip: image(dir, &st["clip"]),
        };
        let group = st["group"].as_i64();
        if kind == "alternative" && group.is_some() && group == last_group {
            pages.last_mut().expect("the group's first page").choices.push(step);
            continue;
        }
        last_group = if kind == "alternative" { group } else { None };
        pages.push(Page {
            kind: if kind == "alternative" { "alternatives".into() } else { kind.clone() },
            condition: st["condition"].as_str().map(String::from),
            how_often: (kind == "conditional").then(|| format!("in {n} of {of} recordings")),
            choices: vec![step],
        });
    }
    pages
}

/// What the person following the guide just did, as Handoff saw it.
#[derive(Debug, Clone, PartialEq)]
pub enum Signal {
    /// A click on a control with this name.
    Click(String),
    /// A window came to the front.
    Window { app: String, title: String },
}

/// Words of a name or title, without numbers and ids, which change from one time to the next
/// ("Invoice 1042 – Supplier Portal" and "Invoice 1043 – Supplier Portal" are the same).
fn words(t: &str) -> HashSet<String> {
    t.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !w.chars().any(|c| c.is_ascii_digit()))
        .map(|w| w.to_lowercase())
        .collect()
}

/// Whether `signal` shows the person has started `step`: they clicked one of its controls, or
/// its window came to the front (the same app, a title with mostly the same words).
pub fn started(step: &FollowStep, signal: &Signal) -> bool {
    match signal {
        Signal::Click(label) => {
            let l = words(label);
            !l.is_empty() && step.targets.iter().any(|t| words(t) == l)
        }
        Signal::Window { app, title } => {
            if step.window_title.is_empty() || !app.eq_ignore_ascii_case(&step.app) {
                return false;
            }
            let (a, b) = (words(title), words(&step.window_title));
            let shared = a.intersection(&b).count();
            shared > 0 && shared * 3 >= a.union(&b).count() * 2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn step(app: &str, window: &str, targets: &[&str]) -> FollowStep {
        FollowStep {
            title: "t".into(),
            detail: String::new(),
            app: app.into(),
            window_title: window.into(),
            image: None,
            notes: Vec::new(),
            scrolls: Vec::new(),
            targets: targets.iter().map(|t| t.to_string()).collect(),
            duration_ms: None,
            clicks: Vec::new(),
            clip: None,
        }
    }

    #[test]
    fn a_step_starts_with_its_control_or_its_window() {
        let s = step("Safari", "Invoice 1042 – Supplier Portal", &["Approve invoice 1042"]);
        assert!(started(&s, &Signal::Click("Approve invoice 1043".into())), "numbers change between times");
        assert!(!started(&s, &Signal::Click("Reject invoice".into())));
        assert!(started(&s, &Signal::Window { app: "Safari".into(), title: "Invoice 1043 – Supplier Portal".into() }));
        assert!(!started(&s, &Signal::Window { app: "Mail".into(), title: "Invoice 1043 – Supplier Portal".into() }));
        assert!(!started(&s, &Signal::Window { app: "Safari".into(), title: "Inbox".into() }));
        assert!(!started(&step("Safari", "", &[]), &Signal::Window { app: "Safari".into(), title: "x".into() }));
    }

    #[test]
    fn reads_a_guide_and_a_procedure_and_a_pack() {
        let dir = tempfile::tempdir().unwrap();
        let guide = dir.path().join("pay");
        std::fs::create_dir_all(guide.join("images")).unwrap();
        std::fs::write(guide.join("images/step-01.webp"), b"x").unwrap();
        std::fs::write(
            guide.join("playbook.json"),
            json!({
                "task": "Pay invoices",
                "prerequisites": ["Portal login"],
                "steps": [{
                    "title": "Approve", "detail": "Click Approve.", "app": "Safari", "window_title": "Portal",
                    "image": "images/step-01.webp", "notes": ["Check the PO"],
                    "scrolls": [{"direction": "down", "distance": 900, "to": "Approve"}],
                    "clicks": [{"target": {"role": "button", "label": "Approve"}}, {"target": null}]
                }]
            })
            .to_string(),
        )
        .unwrap();
        let g = read_guide(&guide).unwrap();
        assert_eq!((g.title.as_str(), g.pages.len()), ("Pay invoices", 1));
        let st = &g.pages[0].choices[0];
        assert_eq!(st.targets, ["Approve"]);
        assert_eq!(st.scrolls, ["Scroll down to “Approve”"]);
        assert!(st.image.as_deref().unwrap().ends_with("images/step-01.webp"));

        let proc_dir = dir.path().join("pay-procedure");
        std::fs::create_dir_all(&proc_dir).unwrap();
        std::fs::write(
            proc_dir.join("playbook.json"),
            json!({
                "task": "Pay invoices",
                "procedure": { "of_runs": 3, "built_at": 0, "steps": [
                    {"index": 1, "kind": "core", "group": null, "title": "Open", "occurs_in": 3},
                    {"index": 2, "kind": "conditional", "group": null, "title": "Ask Finance", "occurs_in": 1, "condition": "over £500"},
                    {"index": 3, "kind": "alternative", "group": 0, "title": "Download", "occurs_in": 2, "targets": ["Download remittance"]},
                    {"index": 4, "kind": "alternative", "group": 0, "title": "From email", "occurs_in": 1},
                    {"index": 5, "kind": "core", "group": null, "title": "Record", "occurs_in": 3}
                ]}
            })
            .to_string(),
        )
        .unwrap();
        let p = read_guide(&proc_dir.join("playbook.json")).unwrap();
        let kinds: Vec<(&str, usize)> = p.pages.iter().map(|pg| (pg.kind.as_str(), pg.choices.len())).collect();
        assert_eq!(kinds, [("core", 1), ("conditional", 1), ("alternatives", 2), ("core", 1)]);
        assert_eq!(p.pages[1].condition.as_deref(), Some("over £500"));
        assert_eq!(p.pages[1].how_often.as_deref(), Some("in 1 of 3 recordings"));
        assert_eq!(p.pages[2].choices[0].targets, ["Download remittance"]);

        std::fs::write(
            dir.path().join("pack.json"),
            json!({ "title": "Handover", "tasks": [{"name": "Pay invoices", "folder": "pay"}, {"name": "Gone", "folder": "missing"}] }).to_string(),
        )
        .unwrap();
        let pack = read_guide(dir.path()).unwrap();
        assert_eq!(pack.pack.len(), 1, "only guides that are there");
        assert!(pack.pages.is_empty());
        assert!(read_guide(&dir.path().join("missing")).is_err());
    }
}

/// The report of checking a guide by following it, for its author, as Markdown.
pub fn check_report(guide_title: &str, date: &str, findings: &[handoff_analyze::check::Finding]) -> String {
    use handoff_analyze::check::FindingKind;
    let mut md = format!("# Checking “{guide_title}”\n\n");
    md.push_str(&format!(
        "Someone followed the guide on {date} while Handoff recorded, and what they did was compared with its steps.\n\n"
    ));
    if findings.is_empty() {
        md.push_str("They did every step of the guide, in about the time it says, and nothing else. Nothing to change.\n");
        return md;
    }
    for (kind, heading) in [
        (FindingKind::NotFound, "Steps not done when following it"),
        (FindingKind::Slow, "Steps that took much longer"),
        (FindingKind::Added, "Steps done that the guide does not have"),
    ] {
        let these: Vec<_> = findings.iter().filter(|f| f.kind == kind).collect();
        if these.is_empty() {
            continue;
        }
        md.push_str(&format!("## {heading}\n\n"));
        for f in these {
            let n = f.step.map(|s| format!("Step {s}: ")).unwrap_or_default();
            md.push_str(&format!("- **{n}{}.** {}\n", f.title.trim_end_matches('.'), f.detail));
        }
        md.push('\n');
    }
    md.push_str("Each is worth a look: a missing or slow step may need a clearer instruction or screenshot; a step that was added may belong in the guide.\n");
    md
}

/// Write the report as `check-<date>.md` and `.pdf` into `dir`; returns the PDF's path.
/// In the brand's colours and fonts; without its logo, as the report goes in any folder.
pub fn write_check_report(dir: &Path, guide_title: &str, date: &str, findings: &[handoff_analyze::check::Finding], brand: &crate::brand::Brand) -> anyhow::Result<std::path::PathBuf> {
    let md = check_report(guide_title, date, findings);
    let stem = format!("check-{}-{}", crate::slug(guide_title), crate::slug(date));
    std::fs::write(dir.join(format!("{stem}.md")), &md)?;
    let pdf = dir.join(format!("{stem}.pdf"));
    let brand = crate::brand::Brand { logo: None, ..brand.clone() };
    crate::pdf::write(&md, dir, &format!("Checking {guide_title}"), &pdf, &brand)?;
    Ok(pdf)
}

#[cfg(test)]
mod report_tests {
    use super::*;
    use handoff_analyze::check::{Finding, FindingKind};

    #[test]
    fn the_report_groups_what_was_found() {
        let f = [
            Finding { kind: FindingKind::Slow, step: Some(2), title: "Approve the supplier".into(), detail: "Took 6 min, against about 20 s in the guide.".into() },
            Finding { kind: FindingKind::Added, step: None, title: "Connect to the VPN".into(), detail: "Done when following the guide, but not in it.".into() },
        ];
        let md = check_report("Approve a new supplier", "31 Oct 2026", &f);
        assert!(md.starts_with("# Checking “Approve a new supplier”"));
        assert!(md.contains("## Steps that took much longer\n\n- **Step 2: Approve the supplier.** Took 6 min"));
        assert!(md.contains("## Steps done that the guide does not have\n\n- **Connect to the VPN.**"));
        assert!(!md.contains("Steps not done"));
        assert!(check_report("X", "today", &[]).contains("Nothing to change"));
        let dir = tempfile::tempdir().unwrap();
        let pdf = write_check_report(dir.path(), "Approve a new supplier", "31 Oct 2026", &f, &Default::default()).unwrap();
        assert!(std::fs::read(pdf).unwrap().starts_with(b"%PDF-"));
    }
}

/// A guide, procedure or pack found in a shared library folder.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SharedGuide {
    pub title: String,
    /// "guide", "procedure" or "pack".
    pub kind: String,
    pub dir: String,
    /// When it was exported (the playbook file's time), milliseconds since the epoch.
    pub modified: i64,
    /// Steps in a guide or procedure, guides in a pack.
    pub count: usize,
}

/// Exported guides, procedures and packs under `root`, a few folders deep, newest first. A
/// pack's own guides are listed as the pack. A file that cannot be read yet (still syncing) is
/// passed over.
pub fn list_shared(root: &Path) -> Vec<SharedGuide> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<SharedGuide>) {
        let modified = |p: &Path| {
            std::fs::metadata(p)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0)
        };
        let read = |p: &Path| std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok());
        if let Some(v) = read(&dir.join("pack.json")) {
            out.push(SharedGuide {
                title: s(&v["title"]),
                kind: "pack".into(),
                dir: dir.display().to_string(),
                modified: modified(&dir.join("pack.json")),
                count: v["tasks"].as_array().map(Vec::len).unwrap_or(0),
            });
            return;
        }
        if let Some(v) = read(&dir.join("playbook.json")) {
            let procedure = v["procedure"].is_object();
            let count = if procedure { v["procedure"]["steps"].as_array() } else { v["steps"].as_array() }.map(Vec::len).unwrap_or(0);
            if !s(&v["task"]).is_empty() && count > 0 {
                out.push(SharedGuide {
                    title: s(&v["task"]),
                    kind: if procedure { "procedure" } else { "guide" }.into(),
                    dir: dir.display().to_string(),
                    modified: modified(&dir.join("playbook.json")),
                    count,
                });
            }
            return;
        }
        if depth == 0 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let p = e.path();
            let hidden = p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.'));
            if p.is_dir() && !hidden {
                walk(&p, depth - 1, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, 4, &mut out);
    out.sort_by_key(|g| std::cmp::Reverse(g.modified));
    out
}

/// A step of a shared guide that has every word of `query` in its title, instruction, notes or
/// screen text: (step number from 1, the text it was found in).
pub fn search_guide(dir: &Path, query: &str) -> Vec<(usize, String)> {
    let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).filter(|w| w.chars().count() >= 2).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let Some(v) = std::fs::read_to_string(dir.join("playbook.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else {
        return Vec::new();
    };
    let steps = if v["procedure"].is_object() { &v["procedure"]["steps"] } else { &v["steps"] };
    let mut out = Vec::new();
    for (i, st) in steps.as_array().into_iter().flatten().enumerate() {
        let text = [s(&st["title"]), s(&st["detail"]), strings(&st["notes"]).join(" "), s(&st["screen_text"])].join(" ");
        let lower = text.to_lowercase();
        if words.iter().all(|w| lower.contains(w.as_str())) {
            out.push((i + 1, text));
        }
    }
    out
}

#[cfg(test)]
mod shared_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_shared_folder_lists_guides_procedures_and_packs() {
        let root = tempfile::tempdir().unwrap();
        let write = |rel: &str, v: Value| {
            let p = root.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, v.to_string()).unwrap();
        };
        write("Finance/pay/playbook.json", json!({"task": "Pay invoices", "steps": [{"title": "Approve", "detail": "In the Supplier Portal", "screen_text": "Remittance advice"}]}));
        write("Finance/pay-procedure/playbook.json", json!({"task": "Pay invoices", "procedure": {"of_runs": 3, "steps": [{"title": "Open"}, {"title": "Record"}]}}));
        write("Handover/pack.json", json!({"title": "Handover to Sam", "tasks": [{"name": "Payroll", "folder": "payroll"}]}));
        write("Handover/payroll/playbook.json", json!({"task": "Payroll", "steps": [{"title": "Run payroll"}]}));
        std::fs::create_dir_all(root.path().join("Finance/syncing")).unwrap();
        std::fs::write(root.path().join("Finance/syncing/playbook.json"), "{\"task\": \"Half").unwrap();
        let mut found: Vec<(String, String, usize)> = list_shared(root.path()).into_iter().map(|g| (g.kind, g.title, g.count)).collect();
        found.sort();
        assert_eq!(
            found,
            [
                ("guide".to_string(), "Pay invoices".to_string(), 1),
                ("pack".to_string(), "Handover to Sam".to_string(), 1),
                ("procedure".to_string(), "Pay invoices".to_string(), 2),
            ],
            "the pack's own guide is the pack; a half-synced file is passed over"
        );
        let hits = search_guide(&root.path().join("Finance/pay"), "supplier REMITTANCE");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0, 1);
        assert!(search_guide(&root.path().join("Finance/pay"), "payroll").is_empty());
    }
}
