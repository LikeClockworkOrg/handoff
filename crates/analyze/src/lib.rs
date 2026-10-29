//! Analysis of recorded runs: duration statistics now, step segmentation and model-written
//! descriptions in the next milestone.

pub mod duration;
pub mod idle;

pub use duration::{stats, DurationStats};
pub use idle::{idle_gaps, Gap};
