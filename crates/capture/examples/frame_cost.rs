//! Measures what one kept frame costs: downscale to logical pixels, perceptual hash and
//! lossless WebP encode, as the session worker does them. Run on a real screenshot:
//!
//! ```sh
//! cargo run --release -p handoff-capture --example frame_cost -- shot.png 2.0
//! ```
//!
//! The second argument is the display scale factor (2.0 on Retina).

use handoff_capture::{dedupe::Deduper, screen};
use std::time::Instant;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).ok_or_else(|| anyhow::anyhow!("usage: frame_cost <png> [scale]"))?;
    let scale: f32 = args.get(2).map(|s| s.parse()).transpose()?.unwrap_or(2.0);
    let raw = image::open(path)?.to_rgba8();
    let runs = 5;
    let (mut t_scale, mut t_hash, mut t_encode, mut bytes) = (0.0, 0.0, 0.0, 0);
    for _ in 0..runs {
        let t = Instant::now();
        let img = screen::to_logical(raw.clone(), scale);
        t_scale += t.elapsed().as_secs_f64();
        let t = Instant::now();
        let _ = Deduper::new(10).hash(&img);
        t_hash += t.elapsed().as_secs_f64();
        let t = Instant::now();
        bytes = screen::encode_webp(&img)?.len();
        t_encode += t.elapsed().as_secs_f64();
    }
    let ms = |s: f64| s / runs as f64 * 1000.0;
    println!(
        "{}x{} @{scale}x: downscale {:.0} ms, hash {:.0} ms, webp {:.0} ms, {} KB per frame",
        raw.width(),
        raw.height(),
        ms(t_scale),
        ms(t_hash),
        ms(t_encode),
        bytes / 1024
    );
    Ok(())
}
