//! A handover pack: the tasks someone is taking over, in one folder. Each task's guide (its
//! procedure when it has several recordings) is exported into its own folder as usual; the pack
//! adds an overview of all of them (how long each takes, how often it is done, what it needs)
//! as `index.html` and `handover.md`, one `handover.pdf` with the overview and every guide, and
//! `pack.json` for an agent.

use crate::brand::Brand;
use crate::html::esc;
use crate::markdown::capitalise;
use serde::Serialize;
use std::path::Path;

/// A task in the pack, with the folder its guide was exported to.
#[derive(Debug, Clone, Serialize)]
pub struct PackTask {
    pub name: String,
    /// The task's guide folder, relative to the pack.
    pub folder: String,
    /// How many recordings the guide is built from: several for a procedure, else one.
    pub recordings: usize,
    /// "usually takes 14 min (9 to 22), 5 runs".
    pub usually: Option<String>,
    /// "monthly", from the recording dates.
    pub cadence: Option<String>,
    /// "3 Oct 2026".
    pub last_done: Option<String>,
    pub apps: Vec<String>,
    pub prerequisites: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PackResult {
    pub dir: String,
    pub index_path: String,
    pub pdf_path: String,
    pub tasks: usize,
}

/// What a task's overview line says: "Usually takes 14 min, 5 runs. Monthly, last done 3 Oct."
fn rhythm(t: &PackTask) -> String {
    let mut parts = Vec::new();
    if let Some(u) = &t.usually {
        parts.push(format!("{}.", capitalise(u)));
    }
    match (&t.cadence, &t.last_done) {
        (Some(c), Some(d)) => parts.push(format!("{}, last done {d}.", capitalise(c))),
        (None, Some(d)) => parts.push(format!("Last done {d}.")),
        (Some(c), None) => parts.push(format!("{}.", capitalise(c))),
        (None, None) => {}
    }
    parts.join(" ")
}

fn source(t: &PackTask) -> String {
    if t.recordings > 1 {
        format!("the procedure from {} recordings", t.recordings)
    } else {
        "the guide from one recording".into()
    }
}

/// The overview as Markdown. `left_out` names tasks that could not be included and why.
pub fn overview(title: &str, date: &str, tasks: &[PackTask], left_out: &[String], brand: &Brand) -> String {
    let mut md = brand.md_logo();
    md.push_str(&format!("# {title}\n\n"));
    md.push_str(&format!(
        "Prepared {date} {}: {} task{}. Each has its own folder with its guide.\n\n",
        brand.credit(),
        tasks.len(),
        if tasks.len() == 1 { "" } else { "s" }
    ));
    md.push_str("## The tasks\n\n");
    for (i, t) in tasks.iter().enumerate() {
        md.push_str(&format!("### {}. {}\n\n", i + 1, t.name));
        let r = rhythm(t);
        if !r.is_empty() {
            md.push_str(&format!("{r}\n\n"));
        }
        if !t.apps.is_empty() {
            md.push_str(&format!("Apps: {}.\n\n", t.apps.join(", ")));
        }
        if !t.prerequisites.is_empty() {
            md.push_str("Before you start:\n\n");
            for p in &t.prerequisites {
                md.push_str(&format!("- {p}\n"));
            }
            md.push('\n');
        }
        md.push_str(&format!("*{}: {}/guide.html*\n\n", capitalise(&source(t)), t.folder));
    }
    if !left_out.is_empty() {
        md.push_str("## Not included\n\n");
        for l in left_out {
            md.push_str(&format!("- {l}\n"));
        }
        md.push('\n');
    }
    md
}

fn overview_html(title: &str, date: &str, tasks: &[PackTask], left_out: &[String], brand: &Brand, dir: &Path) -> String {
    let mut h = String::from("<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">");
    h.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">");
    h.push_str(&format!("<title>{}</title><style>{}</style></head><body>\n", esc(title), crate::html::style(brand)));
    h.push_str(&crate::html::logo(brand, dir));
    h.push_str(&format!("<h1>{}</h1>\n", esc(title)));
    h.push_str(&format!(
        "<p class=\"muted\">Prepared {} {}: {} task{}.</p>\n<ol class=\"steps\">\n",
        esc(date),
        esc(&brand.credit()),
        tasks.len(),
        if tasks.len() == 1 { "" } else { "s" }
    ));
    for t in tasks {
        h.push_str(&format!(
            "<li><h3><a href=\"{}/guide.html\">{}</a></h3>\n",
            esc(&t.folder),
            esc(&t.name)
        ));
        let r = rhythm(t);
        if !r.is_empty() {
            h.push_str(&format!("<p>{}</p>\n", esc(&r)));
        }
        if !t.apps.is_empty() {
            h.push_str(&format!("<p class=\"facts\">Apps: {}</p>\n", esc(&t.apps.join(", "))));
        }
        if !t.prerequisites.is_empty() {
            h.push_str("<p>Before you start:</p><ul class=\"prereq\">\n");
            for p in &t.prerequisites {
                h.push_str(&format!("<li>{}</li>\n", esc(p)));
            }
            h.push_str("</ul>\n");
        }
        let f = esc(&t.folder);
        h.push_str(&format!(
            "<p class=\"facts\">{}: <a href=\"{f}/guide.html\">guide.html</a>, <a href=\"{f}/guide.pdf\">guide.pdf</a></p></li>\n",
            esc(&capitalise(&source(t)))
        ));
    }
    h.push_str("</ol>\n");
    if !left_out.is_empty() {
        h.push_str("<h2>Not included</h2><ul class=\"prereq\">\n");
        for l in left_out {
            h.push_str(&format!("<li>{}</li>\n", esc(l)));
        }
        h.push_str("</ul>\n");
    }
    h.push_str(&crate::html::footer(brand, " Everything was recorded and written on the recorder's computer."));
    h.push_str("</body></html>\n");
    h
}

/// Write the overview, the combined PDF and `pack.json` into `dir`, where each task's guide was
/// already exported to its `folder`.
pub fn write_pack(dir: &Path, title: &str, date: &str, tasks: &[PackTask], left_out: &[String], brand: &Brand) -> anyhow::Result<PackResult> {
    let exported = brand.write_into(dir)?;
    let brand = &Brand { logo: exported.logo.clone(), ..brand.clone() };
    let md = overview(title, date, tasks, left_out, brand);
    std::fs::write(dir.join("handover.md"), &md)?;
    let index_path = dir.join("index.html");
    std::fs::write(&index_path, overview_html(title, date, tasks, left_out, brand, dir))?;
    // The PDF: the overview, then each guide from its own folder, its images found there.
    let mut all = md;
    for t in tasks {
        let Ok(guide) = std::fs::read_to_string(dir.join(&t.folder).join("guide.md")) else { continue };
        all.push_str("\n\n");
        // The logo is on the overview's first page, not before every guide.
        let guide = guide.strip_prefix(&brand.md_logo()).unwrap_or(&guide).to_string();
        all.push_str(&guide.replace("](images/", &format!("]({}/images/", t.folder)));
    }
    let pdf_path = dir.join("handover.pdf");
    crate::pdf::write(&all, dir, title, &pdf_path, brand)?;
    crate::docx::write(&all, dir, &dir.join("handover.docx"), brand)?;
    let json = serde_json::json!({ "title": title, "prepared": date, "tasks": tasks, "not_included": left_out });
    std::fs::write(dir.join("pack.json"), serde_json::to_string_pretty(&json)?)?;
    Ok(PackResult {
        dir: dir.display().to_string(),
        index_path: index_path.display().to_string(),
        pdf_path: pdf_path.display().to_string(),
        tasks: tasks.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(name: &str, folder: &str, recordings: usize) -> PackTask {
        PackTask {
            name: name.into(),
            folder: folder.into(),
            recordings,
            usually: Some("usually takes 14 min (9 min to 22 min), 5 runs".into()),
            cadence: Some("monthly".into()),
            last_done: Some("3 Oct 2026".into()),
            apps: vec!["Safari".into(), "Mail".into()],
            prerequisites: vec!["A Supplier Portal login".into()],
        }
    }

    #[test]
    fn the_overview_says_how_long_how_often_and_what_each_task_needs() {
        let md = overview("Handover to Sam", "30 October 2026", &[task("Monthly invoices", "monthly-invoices-procedure-2026-10-30", 5)], &["Payroll: no written guide yet".into()], &Brand::default());
        assert!(md.contains("### 1. Monthly invoices"));
        assert!(md.contains("Usually takes 14 min (9 min to 22 min), 5 runs. Monthly, last done 3 Oct 2026."));
        assert!(md.contains("Apps: Safari, Mail."));
        assert!(md.contains("- A Supplier Portal login"));
        assert!(md.contains("*The procedure from 5 recordings: monthly-invoices-procedure-2026-10-30/guide.html*"));
        assert!(md.contains("## Not included\n\n- Payroll: no written guide yet"));
    }

    #[test]
    fn writes_the_pack_with_every_guide_in_one_pdf() {
        let dir = tempfile::tempdir().unwrap();
        for (folder, name) in [("a", "Monthly invoices"), ("b", "Weekly report")] {
            std::fs::create_dir_all(dir.path().join(folder).join("images")).unwrap();
            image::RgbImage::from_pixel(800, 500, image::Rgb([220, 220, 220]))
                .save(dir.path().join(folder).join("images/step-01.webp"))
                .unwrap();
            std::fs::write(
                dir.path().join(folder).join("guide.md"),
                format!("# {name}\n\n## Steps\n\n### 1. Open it (1 min)\n\n![Step 1](images/step-01.webp)\n"),
            )
            .unwrap();
        }
        let tasks = [task("Monthly invoices", "a", 5), task("Weekly report", "b", 1)];
        let r = write_pack(dir.path(), "Handover", "30 October 2026", &tasks, &[], &Brand::default()).unwrap();
        assert_eq!(r.tasks, 2);
        let html = std::fs::read_to_string(&r.index_path).unwrap();
        assert!(html.contains("<a href=\"a/guide.html\">Monthly invoices</a>"));
        assert!(html.contains("The guide from one recording: <a href=\"b/guide.html\">"));
        let pdf = std::fs::read(&r.pdf_path).unwrap();
        // The overview, then each guide on its own page.
        let pages = pdf.windows(11).filter(|w| &w[..10] == b"/Type/Page" && w[10] != b's').count();
        assert!(pages >= 3, "{pages} pages");
        let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.path().join("pack.json")).unwrap()).unwrap();
        assert_eq!(json["tasks"][1]["folder"], "b");
    }
}
