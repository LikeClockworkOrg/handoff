//! Make the video overview of an exported guide, without the app:
//!
//!   cargo run -p handoff-export --release --example overview -- <guide folder> <ffmpeg> [short|standard|full]
//!
//! Captions come from `overview.json` when it fits the guide, else the step titles.
use handoff_export::follow::read_guide;
use handoff_export::video::{self, captions};
use std::path::Path;
use std::time::Instant;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let (dir, ffmpeg) = (Path::new(&args[1]), Path::new(&args[2]));
    let guide = read_guide(dir)?;
    let caps = captions::load(dir, &guide).unwrap_or_else(|| captions::complete(&guide, &[]));
    let t = Instant::now();
    let length = video::Length::parse(args.get(3).map(String::as_str).unwrap_or("standard"));
    let out = video::make(&guide, &caps, length, ffmpeg, |k, n| eprintln!("step {k} of {n}"))?;
    println!("{} in {:.1} s", out.display(), t.elapsed().as_secs_f32());
    Ok(())
}
