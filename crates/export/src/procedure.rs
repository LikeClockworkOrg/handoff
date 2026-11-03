//! A task's procedure (built from several runs, see docs/plan-procedures.md) as a guide folder:
//! guide.md, guide.html with the screenshots embedded, playbook.json and images/. Core steps
//! read as usual; a step only some runs had says how often and when; alternatives read as "one
//! of these".

use crate::html::esc;
use crate::{annotate, ExportResult};
use base64::Engine;
use handoff_analyze::duration::humanize_ms;
use handoff_analyze::procedure::{Kind, ProcStep, Procedure};
use serde_json::json;
use std::path::{Path, PathBuf};

/// A step's screenshot: the file, the clicks to mark on it and the areas to blur (image pixels).
#[derive(Clone)]
pub struct StepImage {
    pub src: PathBuf,
    pub points: Vec<(i32, i32)>,
    pub blur: Vec<(i32, i32, u32, u32)>,
}

#[derive(Clone)]
pub struct ProcedureInput {
    pub task_name: String,
    /// "usually takes 14 min (9 to 22), 5 runs", when the task has counted runs.
    pub usually: Option<String>,
    pub procedure: Procedure,
    /// One per procedure step.
    pub images: Vec<Option<StepImage>>,
    /// The dates of the runs it was built from, most recent first ("30 Oct").
    pub run_dates: Vec<String>,
    /// The colours, fonts, logo and words to export in.
    pub brand: crate::brand::Brand,
}

fn image_name(i: usize) -> String {
    format!("images/step-{:02}.webp", i + 1)
}

/// How often, and when: "In 2 of 5 runs, when the invoice is over £500." for a step that not every
/// run had; empty for core steps.
pub fn how_often(s: &ProcStep, of: usize) -> String {
    if s.kind == Kind::Core {
        return String::new();
    }
    let when = match &s.condition {
        Some(c) => format!("When: {}", c.trim_end_matches('.')),
        None => "When is not known yet".into(),
    };
    format!("In {} of {of} runs. {when}.", s.runs.len())
}

/// Groups of steps as they read: a core or conditional step on its own, alternatives together.
fn blocks(p: &Procedure) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = Vec::new();
    for (i, s) in p.steps.iter().enumerate() {
        match (s.group, out.last_mut()) {
            (Some(g), Some(last)) if p.steps[last[0]].group == Some(g) => last.push(i),
            _ => out.push(vec![i]),
        }
    }
    out
}

pub fn markdown(input: &ProcedureInput) -> String {
    let p = &input.procedure;
    let of = p.runs.len();
    let mut md = input.brand.md_logo();
    md.push_str(&format!("# {}\n\n", input.task_name));
    if let Some(u) = &input.usually {
        md.push_str(&format!("**{}.**\n\n", crate::markdown::capitalise(u)));
    }
    md.push_str(&format!(
        "Built from {of} recordings ({}). Steps marked *sometimes* were not in every run.\n\n## Steps\n\n",
        input.run_dates.join(", ")
    ));
    for (n, block) in blocks(p).iter().enumerate() {
        let first = &p.steps[block[0]];
        if first.kind == Kind::Alternative {
            md.push_str(&format!("### {}. One of these\n\n", n + 1));
            for (k, &i) in block.iter().enumerate() {
                let s = &p.steps[i];
                md.push_str(&format!("{}. **{}** ({})\n\n   {}\n\n", (b'a' + k as u8) as char, s.title, how_often(s, of), s.description));
                if input.images[i].is_some() {
                    md.push_str(&format!("   ![{}]({})\n\n", s.title, image_name(i)));
                }
            }
            continue;
        }
        let s = first;
        let tag = if s.kind == Kind::Conditional { " *(sometimes)*" } else { "" };
        md.push_str(&format!("### {}. {}{tag}\n\n", n + 1, s.title));
        if s.kind == Kind::Conditional {
            md.push_str(&format!("{}\n\n", how_often(s, of)));
        }
        md.push_str(&format!("{}\n\n", s.description));
        for note in &s.notes {
            md.push_str(&format!("> **Why:** {note}\n\n"));
        }
        if input.images[block[0]].is_some() {
            md.push_str(&format!("![{}]({})\n\n", s.title, image_name(block[0])));
        }
        md.push_str(&format!("*Usually about {}.*\n\n", humanize_ms(s.median_ms)));
    }
    md
}

pub fn html(input: &ProcedureInput, dir: &Path) -> String {
    let p = &input.procedure;
    let of = p.runs.len();
    let b64 = base64::engine::general_purpose::STANDARD;
    let img = |i: usize| -> String {
        std::fs::read(dir.join(image_name(i)))
            .map(|bytes| format!("<img alt=\"Step {}\" src=\"data:image/webp;base64,{}\">\n", i + 1, b64.encode(bytes)))
            .unwrap_or_default()
    };
    let mut h = format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>{0}</title><style>{1}</style></head><body>\n{2}<h1>{0}</h1>\n",
        esc(&input.task_name),
        crate::html::style(&input.brand),
        crate::html::logo(&input.brand, dir)
    );
    if let Some(u) = &input.usually {
        h.push_str(&format!("<p class=\"lead\">{}.</p>\n", esc(&crate::markdown::capitalise(u))));
    }
    h.push_str(&format!(
        "<p class=\"muted\">Built from {of} recordings ({}). Steps marked <em>sometimes</em> were not in every run.</p>\n<h2>Steps</h2>\n<ol class=\"steps\">\n",
        esc(&input.run_dates.join(", "))
    ));
    for block in blocks(p) {
        let first = &p.steps[block[0]];
        h.push_str("<li>");
        if first.kind == Kind::Alternative {
            h.push_str("<h3>One of these</h3>\n<ul>\n");
            for &i in &block {
                let s = &p.steps[i];
                h.push_str(&format!(
                    "<li><strong>{}</strong> <span class=\"facts\">{}</span><p>{}</p>{}</li>\n",
                    esc(&s.title),
                    esc(&how_often(s, of)),
                    esc(&s.description),
                    img(i)
                ));
            }
            h.push_str("</ul>");
        } else {
            let s = first;
            let tag = if s.kind == Kind::Conditional { " <em>(sometimes)</em>" } else { "" };
            h.push_str(&format!("<h3>{}{tag}</h3>\n", esc(&s.title)));
            if s.kind == Kind::Conditional {
                h.push_str(&format!("<p class=\"facts\">{}</p>\n", esc(&how_often(s, of))));
            }
            h.push_str(&format!("<p>{}</p>\n", esc(&s.description)));
            for note in &s.notes {
                h.push_str(&format!("<p class=\"note\"><strong>Why:</strong> {}</p>\n", esc(note)));
            }
            h.push_str(&img(block[0]));
            h.push_str(&format!("<p class=\"facts\">Usually about {}.</p>\n", humanize_ms(s.median_ms)));
        }
        h.push_str("</li>\n");
    }
    h.push_str("</ol>\n");
    h.push_str(&format!("<footer>{}Written by Handoff from several recordings of the task.</footer>\n</body></html>\n", esc(&input.brand.footer_lead())));
    h
}

/// The procedure for an agent: every step with how often it occurs, its condition, and the
/// alternatives it belongs to.
pub fn playbook(input: &ProcedureInput) -> serde_json::Value {
    let p = &input.procedure;
    json!({
        "schema_version": crate::json::SCHEMA_VERSION,
        "generator": "handoff",
        "task": input.task_name,
        "usually_takes": input.usually,
        "procedure": {
            "of_runs": p.runs.len(),
            "built_at": p.built_at,
            "steps": p.steps.iter().enumerate().map(|(i, s)| json!({
                "index": i + 1,
                "kind": s.kind,
                "group": s.group,
                "title": s.title,
                "detail": s.description,
                "app": s.app,
                "window_title": handoff_analyze::redact::scrub(&s.window_title),
                "targets": s.targets.iter().map(|t| handoff_analyze::redact::scrub(t)).collect::<Vec<_>>(),
                "occurs_in": s.runs.len(),
                "condition": s.condition,
                "notes": s.notes,
                "median_ms": s.median_ms,
                "image": input.images[i].as_ref().map(|_| image_name(i)),
                // Where the clicks are on that screenshot, as in a recording's playbook.
                "clicks": input.images[i].as_ref().map(|im| im.points.iter().map(|&(x, y)| json!({ "image": { "x": x, "y": y } })).collect::<Vec<_>>()).unwrap_or_default(),
            })).collect::<Vec<_>>(),
        },
    })
}

pub fn export_procedure(input: &ProcedureInput, dest: &Path) -> anyhow::Result<ExportResult> {
    let date = chrono::DateTime::from_timestamp_millis(input.procedure.built_at)
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| "undated".into());
    let dir = dest.join(format!("{}-procedure-{date}", crate::slug(&input.task_name)));
    std::fs::create_dir_all(dir.join("images"))?;
    let exported_brand = input.brand.write_into(&dir)?;
    let branded = ProcedureInput { brand: crate::brand::Brand { logo: exported_brand.logo.clone(), ..input.brand.clone() }, ..input.clone() };
    let input = &branded;
    let mut images = 0;
    for (i, image) in input.images.iter().enumerate() {
        let Some(image) = image else { continue };
        let Ok(img) = image::open(&image.src) else { continue };
        let mut img = img.to_rgba8();
        for &(x, y, w, h) in &image.blur {
            annotate::pixelate(&mut img, x, y, w, h);
        }
        annotate::mark_clicks_in(&mut img, &image.points, input.brand.marker());
        img.save(dir.join(image_name(i)))?;
        images += 1;
    }
    let guide_path = dir.join("guide.md");
    let md = markdown(input);
    std::fs::write(&guide_path, &md)?;
    let pdf_path = dir.join("guide.pdf");
    crate::pdf::write(&md, &dir, &input.task_name, &pdf_path, &input.brand)?;
    let docx_path = dir.join("guide.docx");
    crate::docx::write(&md, &dir, &docx_path, &input.brand)?;
    crate::docx::write_markdown_zip(&dir, &dir.join("guide-for-notion.zip"))?;
    let playbook_path = dir.join("playbook.json");
    std::fs::write(&playbook_path, serde_json::to_string_pretty(&playbook(input))?)?;
    let html_path = dir.join("guide.html");
    std::fs::write(&html_path, html(input, &dir))?;
    Ok(ExportResult {
        dir: dir.display().to_string(),
        guide_path: guide_path.display().to_string(),
        html_path: html_path.display().to_string(),
        pdf_path: pdf_path.display().to_string(),
        docx_path: docx_path.display().to_string(),
        playbook_path: playbook_path.display().to_string(),
        images,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use handoff_analyze::procedure::ProcStep;

    fn step(kind: Kind, group: Option<usize>, title: &str, runs: &[i64], condition: Option<&str>) -> ProcStep {
        ProcStep {
            kind,
            group,
            app: "Safari".into(),
            title: title.into(),
            description: format!("{title}."),
            condition: condition.map(String::from),
            runs: runs.to_vec(),
            members: runs.to_vec(),
            median_ms: 60_000,
            frame: None,
            notes: Vec::new(),
            unclear: false,
            wait: None,
            targets: Vec::new(),
            window_title: String::new(),
        }
    }

    fn input() -> ProcedureInput {
        ProcedureInput {
            task_name: "Monthly supplier invoices".into(),
            usually: Some("usually takes 14 min (9 min to 22 min), 3 runs".into()),
            procedure: Procedure {
                task_id: 1,
                built_at: 1_793_000_000_000,
                runs: vec![3, 2, 1],
                excluded: Vec::new(),
                written: true,
                steps: vec![
                    step(Kind::Core, None, "Open the invoices", &[3, 2, 1], None),
                    step(Kind::Conditional, None, "Ask Finance for a second approval", &[2], Some("the invoice is over £500")),
                    step(Kind::Alternative, Some(0), "Download the remittance", &[3, 2], None),
                    step(Kind::Alternative, Some(0), "Save the remittance from the email", &[1], Some("the portal is down")),
                    step(Kind::Core, None, "Record it in the ledger", &[3, 2, 1], None),
                ],
            },
            images: (0..5).map(|_| None).collect(),
            brand: Default::default(),
            run_dates: vec!["30 Oct".into(), "2 Oct".into(), "4 Sep".into()],
        }
    }

    #[test]
    fn steps_read_with_how_often_and_alternatives_together() {
        let md = markdown(&input());
        assert!(md.contains("### 1. Open the invoices\n"));
        assert!(md.contains("### 2. Ask Finance for a second approval *(sometimes)*"));
        assert!(md.contains("In 1 of 3 runs. When: the invoice is over £500."));
        assert!(md.contains("### 3. One of these"));
        assert!(md.contains("a. **Download the remittance** (In 2 of 3 runs. When is not known yet.)"));
        assert!(md.contains("b. **Save the remittance from the email** (In 1 of 3 runs. When: the portal is down.)"));
        assert!(md.contains("### 4. Record it in the ledger"));
        let pb = playbook(&input());
        assert_eq!(pb["procedure"]["steps"][3]["kind"], "alternative");
        assert_eq!(pb["procedure"]["steps"][1]["condition"], "the invoice is over £500");
        assert_eq!(pb["procedure"]["of_runs"], 3);
    }

    #[test]
    fn export_writes_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let r = export_procedure(&input(), dir.path()).unwrap();
        assert!(r.dir.contains("monthly-supplier-invoices-procedure-20"));
        let html = std::fs::read_to_string(&r.html_path).unwrap();
        assert!(html.contains("<h3>One of these</h3>") && html.contains("(sometimes)"));
    }
}
