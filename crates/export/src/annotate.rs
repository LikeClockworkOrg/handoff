//! Draws click markers, blurring and what the person drew onto a screenshot.

use handoff_store::{Markup, ShapeKind};
use image::{Rgba, RgbaImage};
use imageproc::drawing::{draw_filled_circle_mut, draw_hollow_circle_mut, draw_line_segment_mut, draw_polygon_mut};
use imageproc::point::Point;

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

/// A line `w` pixels thick, as parallel one-pixel lines.
fn thick_line(img: &mut RgbaImage, (x1, y1): (f32, f32), (x2, y2): (f32, f32), w: i32, c: Rgba<u8>) {
    let (dx, dy) = (x2 - x1, y2 - y1);
    let len = (dx * dx + dy * dy).sqrt().max(1.0);
    let (nx, ny) = (-dy / len, dx / len);
    for k in -(w / 2)..=(w / 2) {
        let o = k as f32;
        draw_line_segment_mut(img, (x1 + nx * o, y1 + ny * o), (x2 + nx * o, y2 + ny * o), c);
    }
}

/// Draw the person's boxes and arrows in the click-marker red, then cut the image to their crop.
/// Coordinates are the frame's pixels, as stored.
pub fn apply_markup(img: RgbaImage, markup: &Markup) -> RgbaImage {
    let mut img = img;
    let w = ((img.width() as i32) / 300).clamp(3, 6);
    for s in &markup.shapes {
        let (a, b) = ((s.x1 as f32, s.y1 as f32), (s.x2 as f32, s.y2 as f32));
        match s.kind {
            ShapeKind::Box => {
                let (l, r) = (a.0.min(b.0), a.0.max(b.0));
                let (t, bt) = (a.1.min(b.1), a.1.max(b.1));
                for (p, q) in [((l, t), (r, t)), ((r, t), (r, bt)), ((r, bt), (l, bt)), ((l, bt), (l, t))] {
                    thick_line(&mut img, p, q, w, MARKER);
                }
            }
            ShapeKind::Arrow => {
                thick_line(&mut img, a, b, w, MARKER);
                // The head at `b`, pointing along the line.
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let len = (dx * dx + dy * dy).sqrt().max(1.0);
                let (ux, uy) = (dx / len, dy / len);
                let size = (w * 5) as f32;
                let back = (b.0 - ux * size, b.1 - uy * size);
                let side = (-uy * size * 0.55, ux * size * 0.55);
                let head = [
                    Point::new(b.0.round() as i32, b.1.round() as i32),
                    Point::new((back.0 + side.0).round() as i32, (back.1 + side.1).round() as i32),
                    Point::new((back.0 - side.0).round() as i32, (back.1 - side.1).round() as i32),
                ];
                if head[0] != head[1] && head[1] != head[2] {
                    draw_polygon_mut(&mut img, &head, MARKER);
                }
            }
        }
    }
    match markup.crop {
        Some(c) => {
            let (iw, ih) = img.dimensions();
            let x = c.x.min(iw.saturating_sub(1));
            let y = c.y.min(ih.saturating_sub(1));
            let cw = c.w.clamp(1, iw - x);
            let ch = c.h.clamp(1, ih - y);
            image::imageops::crop_imm(&img, x, y, cw, ch).to_image()
        }
        None => img,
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

#[cfg(test)]
mod markup_tests {
    use super::*;
    use handoff_store::{Area, Shape};

    #[test]
    fn boxes_and_arrows_are_drawn_then_the_image_is_cropped() {
        let img = RgbaImage::from_pixel(400, 300, Rgba([255, 255, 255, 255]));
        let m = Markup {
            crop: Some(Area { x: 50, y: 40, w: 300, h: 200 }),
            shapes: vec![
                Shape { kind: ShapeKind::Box, x1: 100, y1: 100, x2: 200, y2: 150 },
                Shape { kind: ShapeKind::Arrow, x1: 60, y1: 220, x2: 300, y2: 220 },
            ],
        };
        let out = apply_markup(img, &m);
        assert_eq!(out.dimensions(), (300, 200), "cut to the crop");
        // In the cropped image the box's top edge is at y 60, the arrow's line at y 180.
        assert_eq!(*out.get_pixel(100, 60), MARKER);
        assert_eq!(*out.get_pixel(150, 180), MARKER);
        assert_eq!(*out.get_pixel(100, 100), Rgba([255, 255, 255, 255]), "inside the box is untouched");
        let none = apply_markup(RgbaImage::new(10, 10), &Markup::default());
        assert_eq!(none.dimensions(), (10, 10));
    }
}
