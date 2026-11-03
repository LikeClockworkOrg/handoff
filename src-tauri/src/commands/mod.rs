pub mod analyze;
pub mod brand;
pub mod follow;
pub mod library;
pub mod notes;
pub mod pack;
pub mod procedure;
pub mod record;
pub mod report;
pub mod review;
pub mod settings;
pub mod storage;
pub mod video;
pub mod voice;

/// Commands return plain strings as errors so the UI can show them verbatim.
pub fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
