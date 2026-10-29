//! Perceptual-hash duplicate suppression for heartbeat frames.

use image::RgbaImage;
use image_hasher::{HashAlg, Hasher, HasherConfig, ImageHash};

pub struct Deduper {
    hasher: Hasher,
    last: Option<ImageHash>,
    threshold: u32,
}

impl Deduper {
    /// `threshold` is the maximum Hamming distance (out of 256 bits) still treated as "same".
    pub fn new(threshold: u32) -> Self {
        Deduper {
            hasher: HasherConfig::new()
                .hash_alg(HashAlg::Gradient)
                .hash_size(16, 16)
                .to_hasher(),
            last: None,
            threshold,
        }
    }

    pub fn hash(&self, image: &RgbaImage) -> ImageHash {
        self.hasher.hash_image(image)
    }

    /// True when `hash` is within the threshold of the last kept frame. Call [`Deduper::keep`]
    /// for every frame that is persisted so the comparison baseline moves with the recording.
    pub fn is_duplicate(&self, hash: &ImageHash) -> bool {
        self.last
            .as_ref()
            .map(|l| l.dist(hash) <= self.threshold)
            .unwrap_or(false)
    }

    pub fn keep(&mut self, hash: ImageHash) {
        self.last = Some(hash);
    }

    pub fn reset(&mut self) {
        self.last = None;
    }
}

pub fn hash_string(hash: &ImageHash) -> String {
    hash.to_base64()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(seed: u8) -> RgbaImage {
        RgbaImage::from_fn(64, 64, |x, y| {
            let v = ((x * 3 + y * 2) as u32 + seed as u32 * 7) as u8;
            image::Rgba([v, v.wrapping_mul(3), v.wrapping_add(seed), 255])
        })
    }

    #[test]
    fn identical_frames_are_duplicates() {
        let mut d = Deduper::new(10);
        let h = d.hash(&gradient(1));
        assert!(!d.is_duplicate(&h), "nothing kept yet");
        d.keep(h.clone());
        assert!(d.is_duplicate(&d.hash(&gradient(1))));
    }

    #[test]
    fn different_frames_are_not_duplicates() {
        let mut d = Deduper::new(10);
        d.keep(d.hash(&gradient(1)));
        let other = RgbaImage::from_fn(64, 64, |x, y| {
            if (x / 8 + y / 8) % 2 == 0 {
                image::Rgba([255, 255, 255, 255])
            } else {
                image::Rgba([0, 0, 0, 255])
            }
        });
        assert!(!d.is_duplicate(&d.hash(&other)));
        let s = hash_string(&d.hash(&other));
        assert!(!s.is_empty());
    }

    #[test]
    fn reset_clears_baseline() {
        let mut d = Deduper::new(10);
        d.keep(d.hash(&gradient(1)));
        d.reset();
        assert!(!d.is_duplicate(&d.hash(&gradient(1))));
    }
}
