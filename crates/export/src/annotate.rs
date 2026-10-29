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

#[cfg(test)]
mod tests {
    use super::*;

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
