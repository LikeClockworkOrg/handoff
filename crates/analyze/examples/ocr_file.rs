//! Read the text on one image with the OCR models in a folder, and time it:
//!
//! ```sh
//! cargo run --release -p handoff-analyze --example ocr_file -- <models-dir> <image>
//! ```

use handoff_analyze::ocr::Ocr;
use std::time::Instant;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let (dir, path) = match (args.get(1), args.get(2)) {
        (Some(d), Some(p)) => (d, p),
        _ => anyhow::bail!("usage: ocr_file <models-dir> <image>"),
    };
    let t = Instant::now();
    let ocr = Ocr::load(std::path::Path::new(dir))?;
    let loaded = t.elapsed();
    let img = image::open(path)?.to_rgba8();
    let t = Instant::now();
    let text = ocr.text(&img)?;
    println!("{text}");
    eprintln!(
        "{}x{}: models loaded in {:.1}s, text read in {:.1}s, {} lines",
        img.width(),
        img.height(),
        loaded.as_secs_f64(),
        t.elapsed().as_secs_f64(),
        text.lines().count()
    );
    Ok(())
}
