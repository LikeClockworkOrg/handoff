use crate::net;
use anyhow::{anyhow, bail, Context};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

pub const DEFAULT_BASE: &str = "http://127.0.0.1:11434";

/// Model families tried in order when the user has not picked one.
const PREFERRED: &[&str] = &["qwen3", "qwen2.5", "gemma3", "llama3", "mistral", "phi"];

#[derive(Clone)]
pub struct Ollama {
    base: String,
    client: net::Client,
}

#[derive(Debug, Deserialize)]
struct TagsResponse {
    models: Vec<TagModel>,
}

#[derive(Debug, Deserialize)]
struct TagModel {
    name: String,
    /// Set for Ollama's cloud models, which run on ollama.com rather than this computer.
    #[serde(default)]
    remote_host: Option<String>,
    #[serde(default)]
    remote_model: Option<String>,
}

impl TagModel {
    fn runs_here(&self) -> bool {
        self.remote_host.is_none() && self.remote_model.is_none() && !is_cloud_name(&self.name)
    }
}

/// Ollama's cloud models are named with a `cloud` tag (`gpt-oss:120b-cloud`, `qwen3-coder:cloud`).
/// They send the prompt to ollama.com, so Handoff never lists or uses them.
pub fn is_cloud_name(model: &str) -> bool {
    model
        .rsplit_once(':')
        .is_some_and(|(_, tag)| tag == "cloud" || tag.ends_with("-cloud"))
}

/// One line of `ollama pull` progress. `total` and `completed` are bytes of the layer being
/// downloaded, absent while Ollama is resolving or verifying.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct PullProgress {
    pub status: String,
    pub total: Option<u64>,
    pub completed: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct ChatResponse {
    message: ChatMessage,
}

#[derive(Debug, Deserialize)]
struct ChatMessage {
    content: String,
}

impl Ollama {
    /// `base` must be on this computer; requests to anywhere else are refused.
    pub fn new(base: impl Into<String>) -> Self {
        let client = net::local_client(Some(Duration::from_secs(180)), Duration::from_secs(5))
            .expect("http client");
        Ollama {
            base: base.into().trim_end_matches('/').to_string(),
            client,
        }
    }

    /// Installed models that run on this computer, or an error when Ollama is not running.
    pub async fn models(&self) -> anyhow::Result<Vec<String>> {
        net::check_local(&self.base)?;
        let r: TagsResponse = self
            .client
            .get(format!("{}/api/tags", self.base))
            .timeout(Duration::from_secs(3))
            .send()
            .await
            .context("Ollama is not reachable")?
            .error_for_status()?
            .json()
            .await?;
        Ok(r.models.into_iter().filter(TagModel::runs_here).map(|m| m.name).collect())
    }

    /// Download a model, reporting progress as Ollama streams it. Returns once Ollama reports
    /// success; a pull can take many minutes, so there is no overall timeout.
    pub async fn pull(
        &self,
        model: &str,
        mut on_progress: impl FnMut(&PullProgress),
    ) -> anyhow::Result<()> {
        net::check_local(&self.base)?;
        // Ollama does the downloading, but Handoff asked for it: not in offline mode, and never
        // a cloud model.
        if net::offline() {
            bail!(net::OFFLINE_MESSAGE);
        }
        if is_cloud_name(model) {
            bail!("{model} runs on ollama.com, not on this computer, so Handoff does not use it");
        }
        let client = net::local_client(None, Duration::from_secs(5))?;
        let mut resp = client
            .post(format!("{}/api/pull", self.base))
            .json(&json!({ "model": model, "stream": true }))
            .send()
            .await
            .context("Ollama is not reachable")?
            .error_for_status()?;
        let mut buf: Vec<u8> = Vec::new();
        let mut done = false;
        while let Some(chunk) = resp.chunk().await? {
            buf.extend_from_slice(&chunk);
            while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = buf.drain(..=pos).collect();
                if let Some(p) = parse_pull_line(&line)? {
                    done |= p.status == "success";
                    on_progress(&p);
                }
            }
        }
        if let Some(p) = parse_pull_line(&buf)? {
            done |= p.status == "success";
            on_progress(&p);
        }
        if !done {
            return Err(anyhow!("download of {model} stopped before it finished"));
        }
        Ok(())
    }

    /// One chat turn in JSON mode. Returns the parsed object the model produced.
    pub async fn chat_json(
        &self,
        model: &str,
        system: &str,
        user: &str,
        images_b64: &[String],
    ) -> anyhow::Result<Value> {
        self.chat_json_at(model, system, user, images_b64, 0.2).await
    }

    /// As [`Ollama::chat_json`] at a chosen temperature: 0 for questions that should get the
    /// same answer every time (classifications), a little above for writing.
    pub async fn chat_json_at(
        &self,
        model: &str,
        system: &str,
        user: &str,
        images_b64: &[String],
        temperature: f32,
    ) -> anyhow::Result<Value> {
        net::check_local(&self.base)?;
        if is_cloud_name(model) {
            bail!("{model} runs on ollama.com, not on this computer, so Handoff does not use it");
        }
        let mut user_msg = json!({ "role": "user", "content": user });
        if !images_b64.is_empty() {
            user_msg["images"] = json!(images_b64);
        }
        let body = json!({
            "model": model,
            "messages": [
                { "role": "system", "content": system },
                user_msg
            ],
            "format": "json",
            "stream": false,
            "think": false,
            "options": { "temperature": temperature, "seed": 7 }
        });
        let r: ChatResponse = self
            .client
            .post(format!("{}/api/chat", self.base))
            .json(&body)
            .send()
            .await
            .context("Ollama request failed")?
            .error_for_status()?
            .json()
            .await?;
        parse_json_content(&r.message.content)
    }
}

/// Parse one NDJSON line of pull progress; an `error` field becomes an error.
fn parse_pull_line(line: &[u8]) -> anyhow::Result<Option<PullProgress>> {
    let text = std::str::from_utf8(line)?.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let v: Value = serde_json::from_str(text).context("unreadable progress from Ollama")?;
    if let Some(e) = v.get("error").and_then(Value::as_str) {
        return Err(anyhow!("Ollama could not download the model: {e}"));
    }
    Ok(Some(serde_json::from_value(v)?))
}

/// Models sometimes wrap JSON in prose or code fences; find the outermost object.
pub fn parse_json_content(content: &str) -> anyhow::Result<Value> {
    if let Ok(v) = serde_json::from_str::<Value>(content.trim()) {
        return Ok(v);
    }
    let start = content.find('{');
    let end = content.rfind('}');
    match (start, end) {
        (Some(s), Some(e)) if e > s => serde_json::from_str(&content[s..=e])
            .map_err(|e| anyhow!("model did not return JSON: {e}")),
        _ => Err(anyhow!("model did not return JSON")),
    }
}

/// Pick a model: the preferred one if installed, else the first of a known-good family,
/// else whatever is first.
pub fn pick_model(available: &[String], preferred: Option<&str>) -> Option<String> {
    if let Some(p) = preferred.filter(|p| !p.is_empty()) {
        if let Some(m) = available.iter().find(|m| m.as_str() == p || m.split(':').next() == Some(p)) {
            return Some(m.clone());
        }
    }
    for family in PREFERRED {
        if let Some(m) = available.iter().find(|m| m.starts_with(family)) {
            return Some(m.clone());
        }
    }
    available.first().cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_preferred_then_family_then_first() {
        let avail: Vec<String> = ["llava:7b", "llama3.2:latest", "qwen3:4b"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(pick_model(&avail, Some("llama3.2")).as_deref(), Some("llama3.2:latest"));
        assert_eq!(pick_model(&avail, Some("missing")).as_deref(), Some("qwen3:4b"));
        assert_eq!(pick_model(&avail, None).as_deref(), Some("qwen3:4b"));
        let only: Vec<String> = vec!["llava:7b".into()];
        assert_eq!(pick_model(&only, None).as_deref(), Some("llava:7b"));
        assert_eq!(pick_model(&[], None), None);
    }

    #[test]
    fn pull_lines_parse_progress_and_errors() {
        let p = parse_pull_line(br#"{"status":"pulling abc","digest":"sha256:abc","total":100,"completed":40}"#)
            .unwrap()
            .unwrap();
        assert_eq!(p.status, "pulling abc");
        assert_eq!((p.total, p.completed), (Some(100), Some(40)));
        let p = parse_pull_line(b"{\"status\":\"success\"}\n").unwrap().unwrap();
        assert_eq!(p, PullProgress { status: "success".into(), ..Default::default() });
        assert!(parse_pull_line(b"  ").unwrap().is_none());
        let e = parse_pull_line(br#"{"error":"pull model manifest: file does not exist"}"#).unwrap_err();
        assert!(e.to_string().contains("file does not exist"));
    }

    #[test]
    fn json_is_extracted_from_prose_and_fences() {
        let v = parse_json_content("```json\n{\"title\": \"Open portal\"}\n```").unwrap();
        assert_eq!(v["title"], "Open portal");
        let v = parse_json_content("Sure! {\"a\": {\"b\": 1}} done").unwrap();
        assert_eq!(v["a"]["b"], 1);
        assert!(parse_json_content("no json here").is_err());
    }

    #[test]
    fn cloud_models_are_never_listed_or_used() {
        assert!(is_cloud_name("gpt-oss:120b-cloud"));
        assert!(is_cloud_name("qwen3-coder:cloud"));
        assert!(!is_cloud_name("qwen3:4b"));
        assert!(!is_cloud_name("cloudy-model:7b"));
        let tags: TagsResponse = serde_json::from_str(
            r#"{"models":[{"name":"qwen3:4b"},
                {"name":"deepseek-v3.1:671b","remote_model":"deepseek-v3.1:671b","remote_host":"https://ollama.com:443"},
                {"name":"gpt-oss:20b-cloud"}]}"#,
        )
        .unwrap();
        let here: Vec<_> = tags.models.into_iter().filter(TagModel::runs_here).map(|m| m.name).collect();
        assert_eq!(here, ["qwen3:4b"]);
    }
}
