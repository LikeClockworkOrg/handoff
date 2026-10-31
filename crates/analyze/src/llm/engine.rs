//! The model that writes the guide: an Ollama model, or Apple's on-device model on Macs that
//! have it. Both run on this computer.

use super::apple::{self, AppleStatus, APPLE_MODEL};
use super::ollama::{pick_model, Ollama, DEFAULT_BASE};
use serde_json::Value;

#[derive(Clone)]
pub enum Engine {
    Ollama { client: Ollama, model: String },
    Apple,
}

/// Apple's model reads about 4,000 tokens, instructions and answer included: prompts are cut to
/// this many characters for it.
const APPLE_PROMPT_CHARS: usize = 9_000;
/// Ollama's default temperature for writing.
const WRITE_TEMPERATURE: f32 = 0.2;

impl Engine {
    /// The setting value that picks this engine: the Ollama model's name, or `apple-on-device`.
    pub fn id(&self) -> String {
        match self {
            Engine::Ollama { model, .. } => model.clone(),
            Engine::Apple => APPLE_MODEL.to_string(),
        }
    }

    /// For progress messages and logs: "qwen3:4b", "Apple's on-device model".
    pub fn label(&self) -> String {
        match self {
            Engine::Ollama { model, .. } => model.clone(),
            Engine::Apple => "Apple's on-device model".to_string(),
        }
    }

    /// Ask for a JSON reply, at the default temperature for writing.
    pub async fn chat_json(&self, system: &str, user: &str) -> anyhow::Result<Value> {
        self.chat_json_at(system, user, WRITE_TEMPERATURE).await
    }

    pub async fn chat_json_at(&self, system: &str, user: &str, temperature: f32) -> anyhow::Result<Value> {
        match self {
            Engine::Ollama { client, model } => client.chat_json_at(model, system, user, &[], temperature).await,
            Engine::Apple => {
                let user = if user.chars().count() > APPLE_PROMPT_CHARS {
                    let mut cut: String = user.chars().take(APPLE_PROMPT_CHARS).collect();
                    cut.push_str("\n[…]");
                    cut
                } else {
                    user.to_string()
                };
                let reply = apple::respond(system, &user, temperature).await?;
                apple::json_in(&reply)
            }
        }
    }
}

/// The engine to write with: the one chosen in Settings when it is there, else an installed
/// Ollama model, else Apple's on-device model where the Mac has it. `None` when there is none:
/// guides then get plain step names.
pub async fn choose(preferred: Option<&str>) -> Option<Engine> {
    let apple_ok = || apple::status() == AppleStatus::Available;
    if preferred == Some(APPLE_MODEL) && apple_ok() {
        return Some(Engine::Apple);
    }
    let client = Ollama::new(DEFAULT_BASE);
    let ollama = client.models().await.ok().and_then(|m| pick_model(&m, preferred.filter(|p| *p != APPLE_MODEL)));
    match ollama {
        Some(model) => Some(Engine::Ollama { client, model }),
        None if apple_ok() => Some(Engine::Apple),
        None => None,
    }
}
