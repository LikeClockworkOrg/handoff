//! Text recognition with `ocrs` (pure Rust, CPU). The two model files are downloaded once into
//! the app's data folder. Apple Vision can replace this on macOS later.

use anyhow::Context;
use image::RgbaImage;
use ocrs::{ImageSource, OcrEngine, OcrEngineParams};
use rten::Model;
use std::path::{Path, PathBuf};

pub const DETECTION_URL: &str = "https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.rten";
pub const RECOGNITION_URL: &str =
    "https://ocrs-models.s3-accelerate.amazonaws.com/text-recognition.rten";

pub fn model_paths(dir: &Path) -> (PathBuf, PathBuf) {
    (dir.join("text-detection.rten"), dir.join("text-recognition.rten"))
}

pub fn models_present(dir: &Path) -> bool {
    let (d, r) = model_paths(dir);
    d.is_file() && r.is_file()
}

/// Download both model files (about 30 MB together) into `dir`.
pub async fn download_models(dir: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir)?;
    let client = reqwest::Client::new();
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
            .error_for_status()?
            .bytes()
            .await?;
        let tmp = path.with_extension("part");
        std::fs::write(&tmp, &bytes)?;
        std::fs::rename(&tmp, &path)?;
        tracing::info!(path = %path.display(), bytes = bytes.len(), "ocr model downloaded");
    }
    Ok(())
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
