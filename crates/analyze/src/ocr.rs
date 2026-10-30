//! Text recognition with `ocrs` (pure Rust, CPU). The two model files are downloaded once into
//! the app's data folder. Apple Vision can replace this on macOS later.

use anyhow::Context;
use image::RgbaImage;
use ocrs::{ImageSource, OcrEngine, OcrEngineParams};
use rten::Model;
use std::path::{Path, PathBuf};

// The ocrs project publishes its models as ONNX; the older `.rten` copies are no longer served
// (403). Upstream does not promise these URLs stay put either, so a release should host its own
// copy and point these at it.
pub const DETECTION_URL: &str = "https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.onnx";
pub const RECOGNITION_URL: &str =
    "https://ocrs-models.s3-accelerate.amazonaws.com/text-recognition.onnx";

/// Where the two models are kept. Copies downloaded in the older `.rten` format are still used.
pub fn model_paths(dir: &Path) -> (PathBuf, PathBuf) {
    let pick = |name: &str| {
        let rten = dir.join(format!("{name}.rten"));
        if rten.is_file() {
            rten
        } else {
            dir.join(format!("{name}.onnx"))
        }
    };
    (pick("text-detection"), pick("text-recognition"))
}

pub fn models_present(dir: &Path) -> bool {
    let (d, r) = model_paths(dir);
    d.is_file() && r.is_file()
}

/// Download both model files (about 30 MB together) into `dir`.
pub async fn download_models(dir: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir)?;
    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(300))
        .build()?;
    let (det, rec) = model_paths(dir);
    for (url, path) in [(DETECTION_URL, det), (RECOGNITION_URL, rec)] {
        if path.is_file() {
            continue;
        }
        let bytes = client
            .get(url)
            .send()
            .await
            .with_context(|| format!("downloading {url}"))?
            .error_for_status()
            .with_context(|| format!("the text recognition model at {url} is not available"))?
            .bytes()
            .await?;
        let tmp = path.with_extension("part");
        std::fs::write(&tmp, &bytes)?;
        std::fs::rename(&tmp, &path)?;
        tracing::info!(path = %path.display(), bytes = bytes.len(), "ocr model downloaded");
    }
    Ok(())
}

/// Size of the area read around a click, in image pixels: about one button or field.
const NEAR_W: u32 = 320;
const NEAR_H: u32 = 72;

/// The part of `image` inside a `w` x `h` box centred on `(x, y)`, shifted to stay inside the
/// image.
pub fn crop_around(image: &RgbaImage, x: i32, y: i32, w: u32, h: u32) -> RgbaImage {
    let (iw, ih) = image.dimensions();
    let (w, h) = (w.min(iw), h.min(ih));
    let x0 = (x - w as i32 / 2).clamp(0, (iw - w) as i32) as u32;
    let y0 = (y - h as i32 / 2).clamp(0, (ih - h) as i32) as u32;
    image::imageops::crop_imm(image, x0, y0, w, h).to_image()
}

pub struct Ocr {
    engine: OcrEngine,
}

impl Ocr {
    pub fn load(dir: &Path) -> anyhow::Result<Ocr> {
        let (det, rec) = model_paths(dir);
        let detection_model = Model::load_file(&det).context("loading detection model")?;
        let recognition_model = Model::load_file(&rec).context("loading recognition model")?;
        let engine = OcrEngine::new(OcrEngineParams {
            detection_model: Some(detection_model),
            recognition_model: Some(recognition_model),
            ..Default::default()
        })
        .map_err(|e| anyhow::anyhow!("creating OCR engine: {e}"))?;
        Ok(Ocr { engine })
    }

    /// The text under a click: what a crop of `w` x `h` image pixels centred on `(x, y)` reads,
    /// as one short line. Tells the model which button or field was clicked, which the text of
    /// the whole screen cannot.
    pub fn text_near(&self, image: &RgbaImage, x: i32, y: i32) -> anyhow::Result<String> {
        let crop = crop_around(image, x, y, NEAR_W, NEAR_H);
        let text = self.text(&crop)?;
        let line = text.lines().take(2).collect::<Vec<_>>().join(" ");
        Ok(line.chars().take(80).collect::<String>().trim().to_string())
    }

    /// Recognised text, one line per text line found, top to bottom.
    pub fn text(&self, image: &RgbaImage) -> anyhow::Result<String> {
        let rgb = image::DynamicImage::ImageRgba8(image.clone()).to_rgb8();
        let source = ImageSource::from_bytes(rgb.as_raw(), rgb.dimensions())
            .map_err(|e| anyhow::anyhow!("image source: {e}"))?;
        let input = self
            .engine
            .prepare_input(source)
            .map_err(|e| anyhow::anyhow!("prepare input: {e}"))?;
        let text = self
            .engine
            .get_text(&input)
            .map_err(|e| anyhow::anyhow!("recognise: {e}"))?;
        Ok(text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("\n"))
    }
}

#[cfg(test)]
mod model_file_tests {
    use super::*;

    #[test]
    fn onnx_by_default_and_old_rten_copies_still_used() {
        let dir = tempfile::tempdir().unwrap();
        let (d, r) = model_paths(dir.path());
        assert!(d.ends_with("text-detection.onnx") && r.ends_with("text-recognition.onnx"));
        assert!(!models_present(dir.path()));
        std::fs::write(dir.path().join("text-detection.rten"), b"x").unwrap();
        std::fs::write(dir.path().join("text-recognition.onnx"), b"x").unwrap();
        let (d, _) = model_paths(dir.path());
        assert!(d.ends_with("text-detection.rten"));
        assert!(models_present(dir.path()));
    }

    #[test]
    fn crop_stays_inside_the_image() {
        let img = RgbaImage::from_fn(1000, 600, |x, y| image::Rgba([(x % 256) as u8, (y % 256) as u8, 0, 255]));
        let c = crop_around(&img, 500, 300, 320, 72);
        assert_eq!(c.dimensions(), (320, 72));
        assert_eq!(c.get_pixel(0, 0).0[0], (340 % 256) as u8, "centred on x");
        let edge = crop_around(&img, 5, 595, 320, 72);
        assert_eq!(edge.dimensions(), (320, 72));
        assert_eq!(edge.get_pixel(0, 0).0[..2], [0, ((600 - 72) % 256) as u8], "shifted inside");
        let small = RgbaImage::new(100, 50);
        assert_eq!(crop_around(&small, 50, 25, 320, 72).dimensions(), (100, 50));
    }

    #[test]
    fn urls_point_at_onnx() {
        assert!(DETECTION_URL.ends_with(".onnx") && RECOGNITION_URL.ends_with(".onnx"));
    }
}
