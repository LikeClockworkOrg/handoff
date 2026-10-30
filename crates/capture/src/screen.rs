//! Screenshots via `xcap`, scaled down to logical pixels on HiDPI displays and cropped to the
//! window being worked in, so the desktop, other apps and their file names stay out of frames.

use anyhow::{anyhow, Context};
use image::{imageops::FilterType, RgbaImage};
use xcap::Monitor;

pub struct Shot {
    pub image: RgbaImage,
    /// Scale factor of the monitor the shot came from (2.0 on a Retina display).
    pub scale: f32,
    /// The part of the screen the image shows, in the OS's global coordinates: the whole monitor,
    /// or the area it was cropped to. Maps click coordinates onto the image.
    pub mon_x: i32,
    pub mon_y: i32,
    pub mon_w: u32,
    pub mon_h: u32,
}

/// A rectangle in global screen coordinates (points on macOS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: u32, h: u32) -> Self {
        Rect { x, y, w, h }
    }

    /// A box of `w` by `h` centred on a point.
    pub fn around(x: i32, y: i32, w: u32, h: u32) -> Self {
        Rect::new(x - (w / 2) as i32, y - (h / 2) as i32, w, h)
    }

    fn right(&self) -> i32 {
        self.x + self.w as i32
    }

    fn bottom(&self) -> i32 {
        self.y + self.h as i32
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub fn pad(&self, by: u32) -> Rect {
        Rect::new(self.x - by as i32, self.y - by as i32, self.w + 2 * by, self.h + 2 * by)
    }

    pub fn union(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        let (r, b) = (self.right().max(o.right()), self.bottom().max(o.bottom()));
        Rect::new(x, y, (r - x) as u32, (b - y) as u32)
    }

    pub fn intersect(&self, o: &Rect) -> Option<Rect> {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        let (r, b) = (self.right().min(o.right()), self.bottom().min(o.bottom()));
        (r > x && b > y).then(|| Rect::new(x, y, (r - x) as u32, (b - y) as u32))
    }
}

/// How round the system draws window corners, in points: the desktop shows through outside them.
#[cfg(target_os = "macos")]
const WINDOW_CORNER: f64 = 16.0;
#[cfg(target_os = "windows")]
const WINDOW_CORNER: f64 = 8.0;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const WINDOW_CORNER: f64 = 0.0;

/// Capture the monitor that contains `at` and crop it to `area`, the window being worked in.
/// Without an area, or when the area is off that monitor, the whole monitor is kept. With
/// `window` set, the area is exactly a window: the desktop in its rounded corners is made
/// transparent, so the wallpaper does not show at the corners of every screenshot.
pub fn capture_area(at: (i32, i32), area: Option<Rect>, window: bool) -> anyhow::Result<Shot> {
    let shot = capture_monitor_at(at.0, at.1)?;
    let mon = Rect::new(shot.mon_x, shot.mon_y, shot.mon_w, shot.mon_h);
    Ok(match area.and_then(|a| a.intersect(&mon)) {
        Some(r) if r != mon => {
            let mut shot = crop(shot, r);
            if window && Some(r) == area {
                let scale = shot.image.width() as f64 / shot.mon_w.max(1) as f64;
                round_corners(&mut shot.image, WINDOW_CORNER * scale);
            }
            shot
        }
        _ => shot,
    })
}

/// Clear the pixels outside rounded corners of radius `r` (pixels); the edge pixel is kept.
fn round_corners(img: &mut RgbaImage, r: f64) {
    let (w, h) = img.dimensions();
    let n = r.ceil() as u32;
    if n == 0 || w < 2 * n || h < 2 * n {
        return;
    }
    for dy in 0..n {
        for dx in 0..n {
            // Distance from the corner circle's centre, for the pixel's centre.
            let (cx, cy) = (r - (dx as f64 + 0.5), r - (dy as f64 + 0.5));
            if (cx * cx + cy * cy).sqrt() <= r + 0.5 {
                continue;
            }
            for (x, y) in [(dx, dy), (w - 1 - dx, dy), (dx, h - 1 - dy), (w - 1 - dx, h - 1 - dy)] {
                img.get_pixel_mut(x, y).0 = [0, 0, 0, 0];
            }
        }
    }
}

/// Cut `r` (global coordinates, inside the shot) out of a monitor shot.
fn crop(shot: Shot, r: Rect) -> Shot {
    let (iw, ih) = shot.image.dimensions();
    // The image is in logical pixels; map through the monitor size in case they differ.
    let sx = iw as f64 / shot.mon_w.max(1) as f64;
    let sy = ih as f64 / shot.mon_h.max(1) as f64;
    let px = (((r.x - shot.mon_x) as f64 * sx).round().max(0.0) as u32).min(iw - 1);
    let py = (((r.y - shot.mon_y) as f64 * sy).round().max(0.0) as u32).min(ih - 1);
    let pw = ((r.w as f64 * sx).round() as u32).clamp(1, iw - px);
    let ph = ((r.h as f64 * sy).round() as u32).clamp(1, ih - py);
    let image = image::imageops::crop_imm(&shot.image, px, py, pw, ph).to_image();
    Shot {
        image,
        scale: shot.scale,
        mon_x: r.x,
        mon_y: r.y,
        mon_w: r.w,
        mon_h: r.h,
    }
}

/// Capture the monitor that contains the point, falling back to the primary monitor and then to
/// the first one reported. The image is downscaled to logical pixels so a Retina frame is the
/// same size as what the user sees.
pub fn capture_monitor_at(x: i32, y: i32) -> anyhow::Result<Shot> {
    let monitor = match Monitor::from_point(x, y) {
        Ok(m) => m,
        Err(_) => {
            let all = Monitor::all().context("listing monitors")?;
            all.iter()
                .find(|m| m.is_primary().unwrap_or(false))
                .cloned()
                .or_else(|| all.into_iter().next())
                .ok_or_else(|| anyhow!("no monitor found"))?
        }
    };
    let scale = monitor.scale_factor().unwrap_or(1.0);
    let (mon_x, mon_y) = (monitor.x().unwrap_or(0), monitor.y().unwrap_or(0));
    let (mon_w, mon_h) = (monitor.width().unwrap_or(0), monitor.height().unwrap_or(0));
    let image = monitor.capture_image().context("capturing monitor")?;
    Ok(Shot {
        image: to_logical(image, scale),
        scale,
        mon_x,
        mon_y,
        mon_w,
        mon_h,
    })
}

pub fn to_logical(image: RgbaImage, scale: f32) -> RgbaImage {
    if scale <= 1.01 {
        return image;
    }
    let (w, h) = image.dimensions();
    let (lw, lh) = (
        ((w as f32) / scale).round().max(1.0) as u32,
        ((h as f32) / scale).round().max(1.0) as u32,
    );
    image::imageops::resize(&image, lw, lh, FilterType::Triangle)
}

/// Encode as lossless WebP. Screenshots of flat UI compress well; a lossy encoder can replace
/// this later if storage becomes a problem.
pub fn encode_webp(image: &RgbaImage) -> anyhow::Result<Vec<u8>> {
    let mut out = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut out, image::ImageFormat::WebP)
        .context("encoding webp")?;
    Ok(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounded_corners_clear_the_desktop_and_keep_the_window() {
        let mut img = RgbaImage::from_pixel(100, 60, image::Rgba([255, 255, 255, 255]));
        round_corners(&mut img, 16.0);
        for (x, y) in [(0, 0), (99, 0), (0, 59), (99, 59), (2, 2)] {
            assert_eq!(img.get_pixel(x, y).0[3], 0, "corner pixel ({x}, {y})");
        }
        // The edges between the corners and the inside are untouched.
        for (x, y) in [(50, 0), (0, 30), (16, 16), (8, 8), (50, 30)] {
            assert_eq!(img.get_pixel(x, y).0[3], 255, "pixel ({x}, {y})");
        }
        let mut tiny = RgbaImage::from_pixel(10, 10, image::Rgba([255, 255, 255, 255]));
        round_corners(&mut tiny, 16.0);
        assert_eq!(tiny.get_pixel(0, 0).0[3], 255, "too small to round");
    }

    #[test]
    fn logical_scaling_halves_retina() {
        let img = RgbaImage::new(200, 100);
        let out = to_logical(img, 2.0);
        assert_eq!(out.dimensions(), (100, 50));
        let img = RgbaImage::new(200, 100);
        assert_eq!(to_logical(img, 1.0).dimensions(), (200, 100));
    }

    #[test]
    fn rect_union_intersect_contains() {
        let a = Rect::new(10, 10, 100, 50);
        assert!(a.contains(10, 10) && a.contains(109, 59) && !a.contains(110, 30));
        assert_eq!(a.union(&Rect::new(200, 0, 10, 10)), Rect::new(10, 0, 200, 60));
        assert_eq!(a.intersect(&Rect::new(50, 40, 100, 100)), Some(Rect::new(50, 40, 60, 20)));
        assert_eq!(a.intersect(&Rect::new(500, 500, 5, 5)), None);
        assert_eq!(Rect::around(100, 100, 40, 20), Rect::new(80, 90, 40, 20));
        assert_eq!(a.pad(5), Rect::new(5, 5, 110, 60));
    }

    #[test]
    fn crop_keeps_the_area_and_maps_clicks() {
        // A 2x shot already at logical size: 200x100 points on a monitor at (-200, 0).
        let mut img = RgbaImage::new(200, 100);
        img.put_pixel(60, 30, image::Rgba([255, 0, 0, 255]));
        let shot = Shot { image: img, scale: 2.0, mon_x: -200, mon_y: 0, mon_w: 200, mon_h: 100 };
        let out = crop(shot, Rect::new(-150, 20, 50, 40));
        assert_eq!(out.image.dimensions(), (50, 40));
        assert_eq!((out.mon_x, out.mon_y, out.mon_w, out.mon_h), (-150, 20, 50, 40));
        // Global (-140, 30) was image (60, 30); in the crop it is (10, 10).
        assert_eq!(out.image.get_pixel(10, 10), &image::Rgba([255, 0, 0, 255]));
    }

    #[test]
    fn webp_round_trip() {
        let mut img = RgbaImage::new(16, 16);
        img.put_pixel(3, 3, image::Rgba([255, 0, 0, 255]));
        let bytes = encode_webp(&img).unwrap();
        let back = image::load_from_memory(&bytes).unwrap().to_rgba8();
        assert_eq!(back.dimensions(), (16, 16));
        assert_eq!(back.get_pixel(3, 3), &image::Rgba([255, 0, 0, 255]));
    }
}
