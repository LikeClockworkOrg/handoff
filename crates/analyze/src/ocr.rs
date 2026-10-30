//! Text recognition. On macOS, Apple's Vision framework, on the Mac, with nothing to download;
//! it reads small and dense interface text far better. Elsewhere `ocrs` (pure Rust, CPU), whose
//! two model files are downloaded once into the app's data folder.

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

/// Whether text recognition is ready: always on macOS, where Vision needs no files.
pub fn models_present(dir: &Path) -> bool {
    if cfg!(target_os = "macos") {
        return true;
    }
    let (d, r) = model_paths(dir);
    d.is_file() && r.is_file()
}

/// Download both model files (about 30 MB together) into `dir`. Nothing to do on macOS.
pub async fn download_models(dir: &Path) -> anyhow::Result<()> {
    if cfg!(target_os = "macos") {
        return Ok(());
    }
    std::fs::create_dir_all(dir)?;
    let client = crate::net::download_client(Some(std::time::Duration::from_secs(300)))?;
    let (det, rec) = model_paths(dir);
    for (url, path) in [(DETECTION_URL, det), (RECOGNITION_URL, rec)] {
        if path.is_file() {
            continue;
        }
        crate::net::check_download(url)?;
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

/// A piece of recognised text and where it is in the image, in pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub text: String,
}

/// What an image reads: its text in reading order, and each piece with its place.
#[derive(Debug, Clone, Default)]
pub struct Reading {
    pub text: String,
    pub pieces: Vec<Piece>,
}

pub struct Ocr {
    /// None: Apple Vision (macOS).
    engine: Option<OcrEngine>,
}

impl Ocr {
    pub fn load(dir: &Path) -> anyhow::Result<Ocr> {
        if cfg!(target_os = "macos") {
            return Ok(Ocr { engine: None });
        }
        let (det, rec) = model_paths(dir);
        let detection_model = Model::load_file(&det).context("loading detection model")?;
        let recognition_model = Model::load_file(&rec).context("loading recognition model")?;
        let engine = OcrEngine::new(OcrEngineParams {
            detection_model: Some(detection_model),
            recognition_model: Some(recognition_model),
            ..Default::default()
        })
        .map_err(|e| anyhow::anyhow!("creating OCR engine: {e}"))?;
        Ok(Ocr { engine: Some(engine) })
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
        Ok(self.read(image)?.text)
    }

    /// The text and where each piece of it is, for finding personal details to blur.
    pub fn read(&self, image: &RgbaImage) -> anyhow::Result<Reading> {
        let Some(engine) = &self.engine else {
            #[cfg(target_os = "macos")]
            return vision::read(image);
            #[cfg(not(target_os = "macos"))]
            unreachable!("ocrs is always loaded off macOS");
        };
        use ocrs::TextItem;
        let rgb = image::DynamicImage::ImageRgba8(image.clone()).to_rgb8();
        let source = ImageSource::from_bytes(rgb.as_raw(), rgb.dimensions())
            .map_err(|e| anyhow::anyhow!("image source: {e}"))?;
        let input = engine
            .prepare_input(source)
            .map_err(|e| anyhow::anyhow!("prepare input: {e}"))?;
        let words = engine.detect_words(&input).map_err(|e| anyhow::anyhow!("detect: {e}"))?;
        let lines = engine.find_text_lines(&input, &words);
        let found = engine
            .recognize_text(&input, &lines)
            .map_err(|e| anyhow::anyhow!("recognise: {e}"))?;
        let mut reading = Reading::default();
        for line in found.iter().flatten() {
            let text = line.to_string().trim().to_string();
            if text.is_empty() {
                continue;
            }
            let r = line.bounding_rect();
            reading.pieces.push(Piece { x: r.left(), y: r.top(), w: r.width().max(0) as u32, h: r.height().max(0) as u32, text });
        }
        reading.text = reading.pieces.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join("\n");
        Ok(reading)
    }
}

/// Pieces of text Vision found, as (top, left, height, text) in image fractions with the top at 0,
/// joined into lines: pieces whose middles are within half a line's height share a line, left
/// to right, as table cells and labels beside values do.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn reading_order(mut pieces: Vec<(f64, f64, f64, String)>) -> String {
    pieces.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut lines: Vec<(f64, f64, Vec<(f64, String)>)> = Vec::new(); // (middle, height, cells)
    for (top, left, h, text) in pieces {
        let mid = top + h / 2.0;
        match lines.last_mut() {
            Some((m, lh, cells)) if (mid - *m).abs() < lh.max(h) / 2.0 => cells.push((left, text)),
            _ => lines.push((mid, h, vec![(left, text)])),
        }
    }
    lines
        .into_iter()
        .map(|(_, _, mut cells)| {
            cells.sort_by(|a, b| a.0.total_cmp(&b.0));
            cells.into_iter().map(|c| c.1).collect::<Vec<_>>().join("  ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(target_os = "macos")]
mod vision {
    use anyhow::anyhow;
    use image::RgbaImage;
    use objc2::AnyThread;
    use objc2_foundation::{NSArray, NSData, NSDictionary};
    use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel};

    /// Set once Vision has failed to answer: the rest of the session goes without text rather
    /// than waiting on it again.
    static STUCK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    /// The first read after the Mac starts loads Vision's model (about 25 s); a read never takes
    /// longer than this unless Vision has hung.
    const LIMIT: std::time::Duration = std::time::Duration::from_secs(60);

    /// Read the image's text, giving up after [`LIMIT`]. Vision was seen to wait forever inside
    /// TextRecognition on one frame; a guide without that text is better than no guide.
    pub fn read(image: &RgbaImage) -> anyhow::Result<super::Reading> {
        use std::sync::atomic::Ordering;
        if STUCK.load(Ordering::SeqCst) {
            anyhow::bail!("text recognition stopped answering earlier; skipped until Handoff restarts");
        }
        let image = image.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("handoff-vision".into())
            .spawn(move || {
                let _ = tx.send(read_now(&image));
            })?;
        match rx.recv_timeout(LIMIT) {
            Ok(result) => result,
            Err(_) => {
                STUCK.store(true, Ordering::SeqCst);
                tracing::warn!("Vision did not answer in {} s; text recognition is off for this session", LIMIT.as_secs());
                anyhow::bail!("text recognition did not answer")
            }
        }
    }

    fn read_now(image: &RgbaImage) -> anyhow::Result<super::Reading> {
        let (iw, ih) = (image.width() as f64, image.height() as f64);
        let mut png = std::io::Cursor::new(Vec::new());
        image.write_to(&mut png, image::ImageFormat::Png)?;
        objc2::rc::autoreleasepool(|_| {
            let data = NSData::with_bytes(png.get_ref());
            let handler = VNImageRequestHandler::initWithData_options(VNImageRequestHandler::alloc(), &data, &NSDictionary::new());
            let request = VNRecognizeTextRequest::new();
            request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
            request.setUsesLanguageCorrection(true);
            let as_request: &VNRequest = &request;
            handler
                .performRequests_error(&NSArray::from_slice(&[as_request]))
                .map_err(|e| anyhow!("Vision could not read the image: {}", e.localizedDescription()))?;
            let mut pieces = Vec::new();
            let mut boxes = Vec::new();
            for obs in request.results().iter().flat_map(|r| r.iter()) {
                let Some(best) = obs.topCandidates(1).firstObject() else { continue };
                // Vision's box is in fractions of the image with the origin at the bottom left.
                let b = unsafe { obs.boundingBox() };
                let top = 1.0 - (b.origin.y + b.size.height);
                let text = best.string().to_string();
                boxes.push(super::Piece {
                    x: (b.origin.x * iw).round() as i32,
                    y: (top * ih).round() as i32,
                    w: (b.size.width * iw).round() as u32,
                    h: (b.size.height * ih).round() as u32,
                    text: text.clone(),
                });
                pieces.push((top, b.origin.x, b.size.height, text));
            }
            Ok(super::Reading { text: super::reading_order(pieces), pieces: boxes })
        })
    }
}

#[cfg(test)]
mod model_file_tests {
    use super::*;

    #[test]
    fn pieces_on_one_row_read_as_one_line_top_to_bottom() {
        let pieces = vec![
            (0.30, 0.50, 0.04, "£1,250.00".to_string()),
            (0.10, 0.05, 0.05, "Invoices awaiting approval".to_string()),
            (0.31, 0.05, 0.04, "Acme Ltd".to_string()),
            (0.40, 0.05, 0.04, "Northwind".to_string()),
        ];
        assert_eq!(reading_order(pieces), "Invoices awaiting approval\nAcme Ltd  £1,250.00\nNorthwind");
        assert_eq!(reading_order(Vec::new()), "");
    }

    #[test]
    fn onnx_by_default_and_old_rten_copies_still_used() {
        let dir = tempfile::tempdir().unwrap();
        let (d, r) = model_paths(dir.path());
        assert!(d.ends_with("text-detection.onnx") && r.ends_with("text-recognition.onnx"));
        // On macOS Vision needs no files, so text recognition is always ready.
        assert_eq!(models_present(dir.path()), cfg!(target_os = "macos"));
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
