//! Drawing the video's frames (docs/plan-video.md, "Frames"): the opening and closing cards, the
//! camera over each screenshot, and the caption band. While the camera holds still the frame is
//! not drawn again, only sent again.

use super::timeline::{Overview, Shot, INTRO_SECS, OUTRO_SECS};
use ab_glyph::{FontRef, PxScale};
use image::imageops::FilterType;
use image::{Rgba, RgbaImage};
use imageproc::drawing::{draw_filled_rect_mut, draw_hollow_rect_mut, draw_text_mut, text_size};
use imageproc::rect::Rect;
use std::path::Path;

pub const WIDTH: u32 = 1280;
pub const HEIGHT: u32 = 720;
pub const FPS: u32 = 30;

/// The caption band along the bottom.
const BAND: u32 = 112;
const PAD: u32 = 24;
/// The progress line along the top.
const PROGRESS: u32 = 5;
/// Frames of the cross-fade between steps (300 ms).
const FADE_FRAMES: u32 = 9;
/// The camera zooms in at most this far, and not past 1.25 times the screenshot's own pixels.
const MAX_ZOOM: f32 = 2.0;
const CLIP_FPS: f32 = 5.0;

static REGULAR: &[u8] = include_bytes!("../../fonts/NotoSans-Regular.ttf");
static BOLD: &[u8] = include_bytes!("../../fonts/NotoSans-Bold.ttf");

const GROUND: Rgba<u8> = Rgba([236, 236, 238, 255]);
const LINE: Rgba<u8> = Rgba([200, 200, 205, 255]);
const TRACK: Rgba<u8> = Rgba([220, 220, 224, 255]);
const ACCENT: Rgba<u8> = Rgba([10, 99, 214, 255]);
const TEXT: Rgba<u8> = Rgba([29, 29, 31, 255]);
const MUTED: Rgba<u8> = Rgba([110, 110, 115, 255]);
const BAND_BG: Rgba<u8> = Rgba([29, 29, 31, 255]);
const BAND_TEXT: Rgba<u8> = Rgba([255, 255, 255, 255]);
const BAND_MUTED: Rgba<u8> = Rgba([160, 160, 167, 255]);
const TAG: Rgba<u8> = Rgba([245, 195, 91, 255]);

/// The part of a screenshot on screen, in the screenshot's pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}

/// How far the camera zooms on a `w`×`h` screenshot shown `fit_w` pixels wide.
pub fn zoom_for(w: f32, fit_w: f32) -> f32 {
    (w / fit_w * 1.25).clamp(1.0, MAX_ZOOM)
}

/// Where the camera is at `t` (0 to 1 through the step): the whole screenshot for the first
/// third, then easing in to the click over the next 40 %, then holding there. With no click, a
/// slow push towards the middle. Never outside the screenshot.
pub fn camera(w: f32, h: f32, fit_w: f32, click: Option<[f32; 2]>, t: f32) -> View {
    let (cx, cy, z) = match click {
        Some([x, y]) => {
            let p = ease_in_out((t - 0.33) / 0.4);
            (w / 2.0 + (x - w / 2.0) * p, h / 2.0 + (y - h / 2.0) * p, 1.0 + (zoom_for(w, fit_w) - 1.0) * p)
        }
        None => (w / 2.0, h / 2.0, 1.0 + 0.1 * t.clamp(0.0, 1.0)),
    };
    let (vw, vh) = (w / z, h / z);
    View { x: (cx - vw / 2.0).clamp(0.0, w - vw), y: (cy - vh / 2.0).clamp(0.0, h - vh), w: vw, h: vh }
}

/// Where the screenshot sits in the frame: fitted above the caption band, never stretched.
fn fit_rect(w: u32, h: u32) -> (u32, u32, u32, u32) {
    let (aw, ah) = (WIDTH - 2 * PAD, HEIGHT - BAND - 2 * PAD - PROGRESS);
    let s = (aw as f32 / w as f32).min(ah as f32 / h as f32);
    let (fw, fh) = (((w as f32 * s).round() as u32).max(1), ((h as f32 * s).round() as u32).max(1));
    ((WIDTH - fw) / 2, PROGRESS + PAD + (ah - fh) / 2, fw, fh)
}

/// The fonts, colours and logo frames are drawn in: Handoff's, or the guide's brand's.
struct Fonts {
    regular: FontRef<'static>,
    bold: FontRef<'static>,
    accent: Rgba<u8>,
    text: Rgba<u8>,
    muted: Rgba<u8>,
    /// The logo, scaled for the cards (at most 72 pixels high).
    logo: Option<RgbaImage>,
}

impl Fonts {
    #[cfg(test)]
    fn new() -> anyhow::Result<Self> {
        Self::of(&crate::brand::Brand::default())
    }

    fn of(brand: &crate::brand::Brand) -> anyhow::Result<Self> {
        let rgba = |c: Option<(u8, u8, u8)>, d: Rgba<u8>| c.map(|(r, g, b)| Rgba([r, g, b, 255])).unwrap_or(d);
        let logo = brand.logo_path().and_then(|p| image::open(p).ok()).map(|img| {
            let img = img.to_rgba8();
            let h = img.height().min(72).max(1);
            let w = (img.width() as f32 * h as f32 / img.height().max(1) as f32).round().clamp(1.0, 480.0) as u32;
            image::imageops::resize(&img, w, h, FilterType::Triangle)
        });
        Ok(Fonts {
            regular: FontRef::try_from_slice(brand.body_font_bytes().unwrap_or(REGULAR))?,
            bold: FontRef::try_from_slice(brand.heading_font_bytes().or_else(|| brand.body_bold_font_bytes()).unwrap_or(BOLD))?,
            accent: rgba(brand.accent(), ACCENT),
            text: rgba(brand.text(), TEXT),
            muted: rgba(brand.muted(), MUTED),
            logo,
        })
    }
}

/// `text` at the largest size from `max` down to `min` that fits `width`; at `min`, cut at a word
/// with an ellipsis.
fn fit_text(font: &FontRef, text: &str, width: u32, max: f32, min: f32) -> (String, PxScale) {
    let mut size = max;
    while size > min && text_size(PxScale::from(size), font, text).0 > width {
        size -= 2.0;
    }
    let scale = PxScale::from(size);
    if text_size(scale, font, text).0 <= width {
        return (text.to_string(), scale);
    }
    let mut words: Vec<&str> = text.split_whitespace().collect();
    while words.len() > 1 {
        words.pop();
        let t = format!("{}…", words.join(" ").trim_end_matches([',', '.', ':', ';']));
        if text_size(scale, font, &t).0 <= width {
            return (t, scale);
        }
    }
    (format!("{}…", words.first().copied().unwrap_or("")), scale)
}

/// Lines of `text` that fit `width` at `scale`, at most `max_lines` (the last cut with an ellipsis).
fn wrap(font: &FontRef, text: &str, scale: PxScale, width: u32, max_lines: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if text_size(scale, font, &next).0 > width && !line.is_empty() {
            lines.push(std::mem::take(&mut line));
            line = word.to_string();
        } else {
            line = next;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    if lines.len() > max_lines {
        lines.truncate(max_lines);
        let last = lines.last_mut().expect("a line");
        last.push('…');
    }
    lines
}

fn centred(img: &mut RgbaImage, font: &FontRef, scale: PxScale, y: i32, colour: Rgba<u8>, text: &str) {
    let w = text_size(scale, font, text).0 as i32;
    draw_text_mut(img, colour, (WIDTH as i32 - w) / 2, y, scale, font, text);
}

fn progress(img: &mut RgbaImage, done: f32, accent: Rgba<u8>) {
    draw_filled_rect_mut(img, Rect::at(0, 0).of_size(WIDTH, PROGRESS), TRACK);
    let w = ((WIDTH as f32 * done.clamp(0.0, 1.0)).round() as u32).max(1);
    draw_filled_rect_mut(img, Rect::at(0, 0).of_size(w, PROGRESS), accent);
}

fn card(fonts: &Fonts, title: &str, lines: &[String], done: f32) -> RgbaImage {
    let mut img = RgbaImage::from_pixel(WIDTH, HEIGHT, GROUND);
    progress(&mut img, done, fonts.accent);
    let big = PxScale::from(52.0);
    let title_lines = wrap(&fonts.bold, title, big, WIDTH - 200, 2);
    let small = PxScale::from(26.0);
    let height = title_lines.len() as i32 * 66 + lines.len() as i32 * 38 + 12;
    let mut y = (HEIGHT as i32 - height) / 2 - 20;
    if let Some(logo) = &fonts.logo {
        image::imageops::overlay(&mut img, logo, ((WIDTH - logo.width()) / 2) as i64, (y - logo.height() as i32 - 36).max(24) as i64);
    }
    for l in &title_lines {
        centred(&mut img, &fonts.bold, big, y, fonts.text, l);
        y += 66;
    }
    y += 12;
    for l in lines {
        centred(&mut img, &fonts.regular, small, y, fonts.muted, l);
        y += 38;
    }
    centred(&mut img, &fonts.regular, PxScale::from(18.0), HEIGHT as i32 - 52, fonts.muted, "Made with Handoff");
    img
}

fn band(img: &mut RgbaImage, fonts: &Fonts, shot: &Shot) {
    draw_filled_rect_mut(img, Rect::at(0, (HEIGHT - BAND) as i32).of_size(WIDTH, BAND), BAND_BG);
    let x = PAD as i32 + 8;
    let width = WIDTH - 2 * (PAD + 8);
    let label = format!("Step {} of {}", shot.number, shot.of);
    let small = PxScale::from(21.0);
    let y = (HEIGHT - BAND) as i32 + 16;
    draw_text_mut(img, BAND_MUTED, x, y, small, &fonts.regular, &label);
    if let Some(tag) = &shot.tag {
        let lw = text_size(small, &fonts.regular, &label).0 as i32;
        let room = width.saturating_sub(lw as u32 + 24);
        let (tag, scale) = fit_text(&fonts.regular, tag, room, 21.0, 21.0);
        draw_text_mut(img, TAG, x + lw + 24, y, scale, &fonts.regular, &tag);
    }
    let (caption, scale) = fit_text(&fonts.bold, &shot.caption, width, 38.0, 28.0);
    draw_text_mut(img, BAND_TEXT, x, y + 34, scale, &fonts.bold, &caption);
}

/// A screenshot, ready to be drawn at any zoom: copies at the fitted size and larger, so each
/// frame samples from a copy close to the size it needs.
struct Picture {
    rect: (u32, u32, u32, u32),
    /// Width and height of the original, which views are measured in.
    w: f32,
    h: f32,
    levels: Vec<RgbaImage>,
}

impl Picture {
    fn open(path: &Path) -> Option<Picture> {
        let img = image::open(path).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        let rect = fit_rect(w, h);
        let levels = [1.0f32, 1.5, MAX_ZOOM]
            .iter()
            .map(|f| ((rect.2 as f32 * f).round() as u32).min(w).max(rect.2))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .map(|lw| {
                let lh = ((h as f32 * lw as f32 / w as f32).round() as u32).max(1);
                if lw == w { img.clone() } else { image::imageops::resize(&img, lw, lh, FilterType::Triangle) }
            })
            .collect();
        Some(Picture { rect, w: w as f32, h: h as f32, levels })
    }

    /// Draw `view` of the picture into its place in `img`.
    fn draw(&self, img: &mut RgbaImage, view: View) {
        let (rx, ry, rw, rh) = self.rect;
        draw_hollow_rect_mut(img, Rect::at(rx as i32 - 1, ry as i32 - 1).of_size(rw + 2, rh + 2), LINE);
        let full = view.w >= self.w - 0.5;
        if full {
            image::imageops::replace(img, &self.levels[0], rx as i64, ry as i64);
            return;
        }
        // The smallest copy with at least one pixel for each pixel on screen.
        let need = rw as f32 * self.w / view.w;
        let src = self.levels.iter().find(|l| l.width() as f32 >= need).unwrap_or_else(|| self.levels.last().expect("a level"));
        let k = src.width() as f32 / self.w;
        let (sw, sh) = (src.width() as f32 - 1.0, src.height() as f32 - 1.0);
        for dy in 0..rh {
            let sy = ((view.y + (dy as f32 + 0.5) / rh as f32 * view.h) * k - 0.5).clamp(0.0, sh);
            for dx in 0..rw {
                let sx = ((view.x + (dx as f32 + 0.5) / rw as f32 * view.w) * k - 0.5).clamp(0.0, sw);
                img.put_pixel(rx + dx, ry + dy, bilinear(src, sx, sy));
            }
        }
    }
}

fn bilinear(img: &RgbaImage, x: f32, y: f32) -> Rgba<u8> {
    let (x0, y0) = (x.floor() as u32, y.floor() as u32);
    let (x1, y1) = ((x0 + 1).min(img.width() - 1), (y0 + 1).min(img.height() - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let (a, b, c, d) = (img.get_pixel(x0, y0).0, img.get_pixel(x1, y0).0, img.get_pixel(x0, y1).0, img.get_pixel(x1, y1).0);
    let mut out = [0u8; 4];
    for i in 0..4 {
        let top = a[i] as f32 + (b[i] as f32 - a[i] as f32) * fx;
        let bottom = c[i] as f32 + (d[i] as f32 - c[i] as f32) * fx;
        out[i] = (top + (bottom - top) * fy).round() as u8;
    }
    Rgba(out)
}

fn blend(from: &RgbaImage, to: &RgbaImage, t: f32) -> RgbaImage {
    let mut out = to.clone();
    for (o, f) in out.pixels_mut().zip(from.pixels()) {
        for i in 0..3 {
            o.0[i] = (f.0[i] as f32 + (o.0[i] as f32 - f.0[i] as f32) * t).round() as u8;
        }
    }
    out
}

fn clip_frames(path: &Path, rect: (u32, u32, u32, u32)) -> Vec<RgbaImage> {
    use image::AnimationDecoder;
    let Ok(file) = std::fs::File::open(path) else { return Vec::new() };
    let Ok(decoder) = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(file)) else { return Vec::new() };
    decoder
        .into_frames()
        .filter_map(Result::ok)
        .map(|f| image::imageops::resize(f.buffer(), rect.2, rect.3, FilterType::Triangle))
        .collect()
}

fn frames_for(secs: f32) -> u32 {
    (secs * FPS as f32).round() as u32
}

/// How many frames the video has.
pub fn frame_count(o: &Overview) -> u32 {
    frames_for(INTRO_SECS) + o.shots.iter().map(|s| frames_for(s.secs)).sum::<u32>() + frames_for(OUTRO_SECS)
}

/// Draw every frame of the video, in order, handing each to `emit`. `progress(step, steps)` is
/// called as each step starts.
pub fn render(
    o: &Overview,
    brand: &crate::brand::Brand,
    mut emit: impl FnMut(&RgbaImage) -> anyhow::Result<()>,
    mut progress_of: impl FnMut(usize, usize),
) -> anyhow::Result<u32> {
    let fonts = Fonts::of(brand)?;
    let total = frame_count(o) as f32;
    let mut sent = 0u32;
    let mut last: Option<RgbaImage> = None;

    // Sends `frame`, cross-fading from the last frame sent for the first frames of a new part.
    let mut send = |frame: &RgbaImage, i: u32, last: &mut Option<RgbaImage>, sent: &mut u32| -> anyhow::Result<()> {
        match last.as_ref().filter(|_| i < FADE_FRAMES) {
            Some(prev) => emit(&blend(prev, frame, (i + 1) as f32 / (FADE_FRAMES + 1) as f32))?,
            None => emit(frame)?,
        }
        *sent += 1;
        Ok(())
    };

    let subtitle = vec![o.subtitle.clone()];
    let intro = frames_for(INTRO_SECS);
    let mut frame = card(&fonts, &o.title, &subtitle, 0.0);
    for i in 0..intro {
        if i % FPS == 0 {
            frame = card(&fonts, &o.title, &subtitle, sent as f32 / total);
        }
        send(&frame, i, &mut last, &mut sent)?;
    }
    last = Some(frame);

    for (k, shot) in o.shots.iter().enumerate() {
        progress_of(k + 1, o.shots.len());
        let n = frames_for(shot.secs);
        let picture = shot.image.as_deref().and_then(Picture::open);
        let clip = match (&shot.clip, &picture) {
            (Some(path), Some(p)) => clip_frames(path, p.rect),
            _ => Vec::new(),
        };
        let mut base = RgbaImage::from_pixel(WIDTH, HEIGHT, GROUND);
        band(&mut base, &fonts, shot);
        let mut frame = base.clone();
        let mut drawn: Option<(View, usize)> = None;
        for i in 0..n {
            let t = i as f32 / n.max(1) as f32;
            let key = match &picture {
                Some(p) if !clip.is_empty() => (View { x: 0.0, y: 0.0, w: p.w, h: p.h }, (i as f32 / FPS as f32 * CLIP_FPS) as usize % clip.len()),
                Some(p) => (camera(p.w, p.h, p.rect.2 as f32, shot.click, t), 0),
                None => (View { x: 0.0, y: 0.0, w: 0.0, h: 0.0 }, 0),
            };
            // The progress line moves every frame, the picture only when the camera does.
            if drawn != Some(key) {
                frame = base.clone();
                if let Some(p) = &picture {
                    if clip.is_empty() {
                        p.draw(&mut frame, key.0);
                    } else {
                        let (rx, ry, rw, rh) = p.rect;
                        draw_hollow_rect_mut(&mut frame, Rect::at(rx as i32 - 1, ry as i32 - 1).of_size(rw + 2, rh + 2), LINE);
                        image::imageops::replace(&mut frame, &clip[key.1], rx as i64, ry as i64);
                    }
                }
                drawn = Some(key);
            }
            if i % 3 == 0 || i + 1 == n {
                progress(&mut frame, sent as f32 / total, fonts.accent);
            }
            send(&frame, i, &mut last, &mut sent)?;
        }
        last = Some(frame);
    }

    let mut lines = vec!["The full guide is in guide.html".to_string()];
    if o.left_out > 0 {
        lines.push(if o.left_out == 1 {
            "1 step done only sometimes is in the guide, not in this video".to_string()
        } else {
            format!("{} steps done only sometimes are in the guide, not in this video", o.left_out)
        });
    }
    let outro = frames_for(OUTRO_SECS);
    let frame = card(&fonts, &o.title, &lines, 1.0);
    for i in 0..outro {
        send(&frame, i, &mut last, &mut sent)?;
    }
    Ok(sent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_camera_starts_whole_ends_on_the_click_and_stays_inside() {
        let (w, h, fit) = (2000.0, 1200.0, 900.0);
        assert_eq!(camera(w, h, fit, Some([1900.0, 1150.0]), 0.0), View { x: 0.0, y: 0.0, w, h });
        let end = camera(w, h, fit, Some([1900.0, 1150.0]), 1.0);
        assert_eq!((end.w, end.h), (w / MAX_ZOOM, h / MAX_ZOOM));
        // A click in the corner: the view stops at the edge, with the click in it.
        assert!(end.x + end.w <= w + 0.01 && end.y + end.h <= h + 0.01);
        assert!(end.x <= 1900.0 && 1900.0 <= end.x + end.w && end.y <= 1150.0 && 1150.0 <= end.y + end.h);
        for i in 0..=20 {
            let v = camera(w, h, fit, Some([30.0, 20.0]), i as f32 / 20.0);
            assert!(v.x >= 0.0 && v.y >= 0.0 && v.x + v.w <= w + 0.01 && v.y + v.h <= h + 0.01, "{v:?}");
        }
    }

    #[test]
    fn small_screenshots_are_not_blown_up() {
        assert_eq!(zoom_for(600.0, 600.0), 1.25);
        assert_eq!(zoom_for(500.0, 900.0), 1.0);
        assert_eq!(zoom_for(4000.0, 900.0), MAX_ZOOM);
    }

    #[test]
    fn without_a_click_the_camera_pushes_in_gently() {
        let v = camera(1000.0, 500.0, 800.0, None, 1.0);
        assert!((1000.0 / v.w - 1.1).abs() < 0.001);
        assert!((v.x + v.w / 2.0 - 500.0).abs() < 0.01);
    }

    #[test]
    fn screenshots_fit_above_the_band_without_stretching() {
        for (w, h) in [(2880, 1800), (800, 2000), (3000, 400)] {
            let (x, y, fw, fh) = fit_rect(w, h);
            assert!(x + fw <= WIDTH && y + fh <= HEIGHT - BAND, "{w}x{h}");
            let ratio = (fw as f32 / fh as f32) / (w as f32 / h as f32);
            assert!((ratio - 1.0).abs() < 0.02, "{w}x{h}");
        }
    }

    #[test]
    fn the_brand_colours_the_progress_line_and_puts_its_logo_on_the_cards() {
        let dir = tempfile::tempdir().unwrap();
        let logo = dir.path().join("logo.png");
        image::RgbaImage::from_pixel(160, 80, Rgba([255, 0, 255, 255])).save(&logo).unwrap();
        let brand = crate::brand::Brand { accent: Some("#0a7c3e".into()), logo: Some(logo.display().to_string()), ..Default::default() };
        let o = Overview { title: "Pay invoices".into(), subtitle: "1 step".into(), shots: Vec::new(), left_out: 0 };
        let mut first: Option<RgbaImage> = None;
        render(&o, &brand, |f| { first.get_or_insert_with(|| f.clone()); Ok(()) }, |_, _| {}).unwrap();
        let f = first.unwrap();
        assert_eq!(*f.get_pixel(0, 0), Rgba([10, 124, 62, 255]), "progress line in the accent");
        assert!(f.pixels().any(|p| *p == Rgba([255, 0, 255, 255])), "the logo is on the opening card");
        let mut plain: Option<RgbaImage> = None;
        render(&o, &crate::brand::Brand::default(), |f| { plain.get_or_insert_with(|| f.clone()); Ok(()) }, |_, _| {}).unwrap();
        assert_eq!(*plain.unwrap().get_pixel(0, 0), ACCENT, "Handoff's blue without a brand");
    }

    #[test]
    fn long_captions_shrink_then_end_in_an_ellipsis() {
        let fonts = Fonts::new().unwrap();
        let (t, s) = fit_text(&fonts.bold, "Open the portal", 1000, 38.0, 28.0);
        assert_eq!((t.as_str(), s.x), ("Open the portal", 38.0));
        let long = "Approve every invoice from the supplier portal that is waiting for a second signature today";
        let (t, _) = fit_text(&fonts.bold, long, 600, 38.0, 28.0);
        assert!(t.ends_with('…') && t.len() < long.len(), "{t}");
    }
}
