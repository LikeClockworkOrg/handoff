//! Draws click markers onto a screenshot.

use image::{Rgba, RgbaImage};
use imageproc::drawing::{draw_filled_circle_mut, draw_hollow_circle_mut};

pub const MARKER: Rgba<u8> = Rgba([220, 38, 38, 255]);
const RING: Rgba<u8> = Rgba([255, 255, 255, 255]);

/// A filled red dot with a white ring at each point. Radius scales a little with image size so
/// markers stay visible on large screens.
pub fn mark_clicks(img: &mut RgbaImage, points: &[(i32, i32)]) {
    let (w, _) = img.dimensions();
    let r = (w as i32 / 110).clamp(8, 18);
    for &(x, y) in points {
        draw_filled_circle_mut(img, (x, y), r + 3, RING);
        draw_filled_circle_mut(img, (x, y), r, MARKER);
        draw_hollow_circle_mut(img, (x, y), r + 4, MARKER);
    }
}

/// Replace a rectangle with coarse blocks of its average colour, so whatever was there cannot
/// be read back. Coordinates are clamped to the image.
pub fn pixelate(img: &mut RgbaImage, x: i32, y: i32, w: u32, h: u32) {
    let (iw, ih) = img.dimensions();
    let x0 = x.clamp(0, iw as i32) as u32;
    let y0 = y.clamp(0, ih as i32) as u32;
    let x1 = (x.saturating_add(w as i32)).clamp(0, iw as i32) as u32;
    let y1 = (y.saturating_add(h as i32)).clamp(0, ih as i32) as u32;
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let block = ((x1 - x0).max(y1 - y0) / 12).clamp(8, 32);
    let mut by = y0;
    while by < y1 {
        let mut bx = x0;
        let bh = block.min(y1 - by);
        while bx < x1 {
            let bw = block.min(x1 - bx);
            let mut sum = [0u64; 4];
            for yy in by..by + bh {
                for xx in bx..bx + bw {
                    let p = img.get_pixel(xx, yy).0;
                    for c in 0..4 {
                        sum[c] += p[c] as u64;
                    }
                }
            }
            let n = (bw * bh) as u64;
            let avg = Rgba([
                (sum[0] / n) as u8,
                (sum[1] / n) as u8,
                (sum[2] / n) as u8,
                (sum[3] / n) as u8,
            ]);
            for yy in by..by + bh {
                for xx in bx..bx + bw {
                    img.put_pixel(xx, yy, avg);
                }
            }
            bx += bw;
        }
        by += bh;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixelate_flattens_detail_inside_and_keeps_outside() {
        let mut img = RgbaImage::from_fn(200, 200, |x, _| {
            if x % 2 == 0 {
                Rgba([0, 0, 0, 255])
            } else {
                Rgba([255, 255, 255, 255])
            }
        });
        pixelate(&mut img, 50, 50, 100, 100);
        let a = img.get_pixel(60, 60);
        let b = img.get_pixel(61, 60);
        assert_eq!(a, b, "inside the region neighbouring pixels are the block average");
        assert!(a.0[0] > 100 && a.0[0] < 160);
        assert_ne!(img.get_pixel(10, 10), img.get_pixel(11, 10), "outside untouched");
        pixelate(&mut img, -50, -50, 20, 20);
        pixelate(&mut img, 500, 500, 20, 20);
    }

    #[test]
    fn marker_is_drawn_and_background_kept() {
        let mut img = RgbaImage::from_pixel(300, 200, Rgba([0, 0, 0, 255]));
        mark_clicks(&mut img, &[(150, 100)]);
        assert_eq!(img.get_pixel(150, 100), &MARKER);
        assert_eq!(img.get_pixel(150, 100 + 10), &RING);
        assert_eq!(img.get_pixel(10, 10), &Rgba([0, 0, 0, 255]));
    }

    #[test]
    fn off_image_points_do_not_panic() {
        let mut img = RgbaImage::from_pixel(50, 50, Rgba([0, 0, 0, 255]));
        mark_clicks(&mut img, &[(-20, -20), (200, 200), (49, 49)]);
    }
}
