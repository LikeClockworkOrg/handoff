//! The caption comparison (docs/plan-video.md): sends the same long step titles to each local
//! model through the app's own prompt and checks, and writes a side-by-side report.
//!
//!   cargo run -p handoff-export --release --example caption_eval -- <titles.txt> <report.md> [model...]
//!
//! Models are Ollama names or `apple-on-device`; default qwen3:4b, qwen3:8b and Apple's model.
//! Each model answers twice, to show how steady it is.
use handoff_analyze::llm::apple::{self, AppleStatus, APPLE_MODEL};
use handoff_analyze::llm::engine::Engine;
use handoff_analyze::llm::ollama::{Ollama, DEFAULT_BASE};
use handoff_export::follow::{FollowStep, Guide, Page};
use handoff_export::video::captions;
use std::fmt::Write;
use std::time::Instant;

const RUNS: usize = 2;

fn guide(titles: &[String]) -> Guide {
    Guide {
        title: "Office tasks".into(),
        dir: String::new(),
        prerequisites: Vec::new(),
        pages: titles
            .iter()
            .map(|t| Page {
                kind: "core".into(),
                condition: None,
                how_often: None,
                choices: vec![FollowStep {
                    title: t.clone(),
                    detail: String::new(),
                    app: String::new(),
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

struct Run {
    secs: f32,
    /// Per title: the checked caption, or what the model said when it failed the check.
    captions: Vec<Result<String, String>>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let titles: Vec<String> = std::fs::read_to_string(&args[1])?
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(String::from)
        .collect();
    let models: Vec<String> = if args.len() > 3 { args[3..].to_vec() } else { vec!["qwen3:4b".into(), "qwen3:8b".into(), APPLE_MODEL.into()] };
    let g = guide(&titles);
    let pages = captions::to_shorten(&g);

    let mut results: Vec<(String, Vec<Run>)> = Vec::new();
    for m in &models {
        let engine = if m == APPLE_MODEL {
            if apple::status() != AppleStatus::Available {
                eprintln!("{m}: not available here, skipped");
                continue;
            }
            Engine::Apple
        } else {
            Engine::Ollama { client: Ollama::new(DEFAULT_BASE), model: m.clone() }
        };
        let mut runs = Vec::new();
        for r in 0..RUNS {
            let t = Instant::now();
            let mut caps: Vec<Result<String, String>> = vec![Err("no reply".into()); titles.len()];
            for chunk in pages.chunks(captions::PER_CALL) {
                let reply = engine.chat_json(captions::SYSTEM, &captions::user_prompt(&g, chunk)).await;
                let Ok(v) = reply else {
                    eprintln!("{m}: {}", reply.unwrap_err());
                    continue;
                };
                let list = v["captions"].as_array().cloned().unwrap_or_default();
                for (i, c) in captions::parse(&v, &g, chunk) {
                    let said = list.iter().find(|x| x["step"].as_u64() == Some(i as u64 + 1)).and_then(|x| x["text"].as_str()).unwrap_or("(none)");
                    caps[i] = c.ok_or_else(|| said.to_string());
                }
            }
            let secs = t.elapsed().as_secs_f32();
            eprintln!("{m} run {}: {:.1} s, {} of {} passed", r + 1, secs, caps.iter().filter(|c| c.is_ok()).count(), titles.len());
            runs.push(Run { secs, captions: caps });
        }
        results.push((engine.label(), runs));
    }

    let mut md = String::new();
    writeln!(md, "# Caption comparison\n")?;
    writeln!(md, "{} long step titles (11 to 16 words), each model asked {RUNS} times with the app's prompt and checks.\n", titles.len())?;
    writeln!(md, "| Model | Passed the checks | Same caption both times | Time for {} titles |", titles.len())?;
    writeln!(md, "|---|---|---|---|")?;
    for (label, runs) in &results {
        let passed: Vec<usize> = runs.iter().map(|r| r.captions.iter().filter(|c| c.is_ok()).count()).collect();
        let same = (0..titles.len()).filter(|&i| runs.iter().all(|r| r.captions[i] == runs[0].captions[i])).count();
        let secs: Vec<String> = runs.iter().map(|r| format!("{:.0} s", r.secs)).collect();
        writeln!(md, "| {label} | {} of {} | {same} | {} |", passed.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(", "), titles.len(), secs.join(", "))?;
    }
    writeln!(md, "\n## Every caption (first run)\n")?;
    writeln!(md, "Struck through: failed the checks (shown as the model wrote it); the step title then stands in.\n")?;
    let header: Vec<&str> = results.iter().map(|(l, _)| l.as_str()).collect();
    writeln!(md, "| Title | {} |", header.join(" | "))?;
    writeln!(md, "|---|{}|", vec!["---"; header.len()].join("|"))?;
    for (i, t) in titles.iter().enumerate() {
        let cells: Vec<String> = results
            .iter()
            .map(|(_, runs)| match &runs[0].captions[i] {
                Ok(c) => c.clone(),
                Err(said) => format!("~~{}~~", said.replace('|', "/")),
            })
            .collect();
        writeln!(md, "| {} | {} |", t, cells.join(" | "))?;
    }
    std::fs::write(&args[2], md)?;
    println!("{}", args[2]);
    Ok(())
}
