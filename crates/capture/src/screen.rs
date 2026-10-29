//! Screenshots via `xcap`, scaled down to logical pixels on HiDPI displays.

use anyhow::{anyhow, Context};
use image::{imageops::FilterType, RgbaImage};
use xcap::Monitor;

pub struct Shot {
    pub image: RgbaImage,
    /// Scale factor of the monitor the shot came from (2.0 on a Retina display).
    pub scale: f32,
    /// Monitor rectangle as the OS reports it, used to map click coordinates onto the image.
    pub mon_x: i32,
    pub mon_y: i32,
    pub mon_w: u32,
    pub mon_h: u32,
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
    fn logical_scaling_halves_retina() {
        let img = RgbaImage::new(200, 100);
        let out = to_logical(img, 2.0);
        assert_eq!(out.dimensions(), (100, 50));
        let img = RgbaImage::new(200, 100);
        assert_eq!(to_logical(img, 1.0).dimensions(), (200, 100));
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
