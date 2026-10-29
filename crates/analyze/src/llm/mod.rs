//! Local model access through Ollama, plus the prompts that turn a step into words.

pub mod ollama;
pub mod prompts;

pub use ollama::{pick_model, Ollama};
pub use prompts::{GuideSummary, StepContext, StepDescription};
