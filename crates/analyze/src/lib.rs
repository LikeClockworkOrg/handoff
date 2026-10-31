//! Analysis of recorded runs: duration statistics, idle gaps, step segmentation, OCR and
//! model-written step descriptions through Ollama.

pub mod check;
pub mod duration;
pub mod idle;
pub mod llm;
pub mod net;
pub mod ocr;
pub mod procedure;
pub mod redact;
pub mod segment;

pub use duration::{stats, DurationStats};
pub use idle::{idle_gaps, Gap};
pub use segment::{segment, Segment, SegmentConfig};
