pub mod analyze;
pub mod library;
pub mod record;
pub mod review;
pub mod settings;

/// Commands return plain strings as errors so the UI can show them verbatim.
pub fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
