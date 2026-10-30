//! Voice notes from the UI: start and stop the microphone, get the transcript back to check
//! and edit before it is saved as a note.

use super::err;
use crate::state::AppState;
use crate::voice::{self, Recorder};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

#[derive(Debug, Clone, Serialize)]
pub struct VoiceStatus {
    /// `apple` or `whisper`.
    pub engine: String,
    /// Engines this platform offers.
    pub engines: Vec<&'static str>,
    pub whisper_ready: bool,
    pub recording: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DownloadProgress {
    pub done: u64,
    pub total: Option<u64>,
}

fn engines() -> Vec<&'static str> {
    if cfg!(target_os = "macos") {
        vec!["apple", "whisper"]
    } else {
        vec!["whisper"]
    }
}

fn engine(state: &AppState) -> String {
    let chosen = state.store.lock().unwrap().setting("transcriber").ok().flatten();
    match chosen.as_deref() {
        Some(e) if engines().contains(&e) => e.to_string(),
        _ => engines()[0].to_string(),
    }
}

fn models_dir(state: &AppState) -> std::path::PathBuf {
    state.data_dir.join("models")
}

#[tauri::command]
pub fn voice_status(state: State<AppState>) -> VoiceStatus {
    VoiceStatus {
        engine: engine(&state),
        engines: engines(),
        whisper_ready: voice::whisper_model_path(&models_dir(&state)).is_file(),
        recording: state.voice.lock().unwrap().is_some(),
    }
}

#[tauri::command]
pub fn start_voice(state: State<AppState>) -> Result<(), String> {
    let mut slot = state.voice.lock().unwrap();
    if slot.is_some() {
        return Err("Already listening.".into());
    }
    *slot = Some(Recorder::start()?);
    tracing::info!("voice note recording");
    Ok(())
}

#[tauri::command]
pub fn cancel_voice(state: State<AppState>) {
    if let Some(r) = state.voice.lock().unwrap().take() {
        let _ = r.stop();
    }
}

/// Stop listening and return the transcript. Nothing is saved until the person saves the note.
#[tauri::command]
pub async fn stop_voice(state: State<'_, AppState>) -> Result<String, String> {
    let recorder = state.voice.lock().unwrap().take().ok_or("Not listening.")?;
    let engine = engine(&state);
    let models = models_dir(&state);
    let tmp = state.data_dir.join("tmp");
    let text = tauri::async_runtime::spawn_blocking(move || -> Result<String, String> {
        let samples = recorder.stop()?;
        if samples.len() < (voice::RATE / 2) as usize {
            return Err("That was too short to hear anything. Hold on a moment longer.".into());
        }
        if !voice::has_sound(&samples) {
            return Err("No sound came through. Check that Handoff may use the microphone in System Settings, Privacy & Security, Microphone.".into());
        }
        let started = std::time::Instant::now();
        let text = match engine.as_str() {
            "apple" => voice::transcribe_apple(&tmp, &samples)?,
            _ => voice::transcribe_whisper(&models, &samples)?,
        };
        tracing::info!(engine = %engine, seconds = samples.len() as f32 / voice::RATE as f32, took_ms = started.elapsed().as_millis() as u64, "voice note transcribed");
        Ok(text)
    })
    .await
    .map_err(err)??;
    if text.trim().is_empty() {
        return Err("No words were recognised. Try again a little closer to the microphone.".into());
    }
    Ok(text.trim().to_string())
}

/// Download the Whisper model (about 150 MB) once, reporting `whisper-download-progress`.
#[tauri::command]
pub async fn download_whisper_model(app: AppHandle, state: State<'_, AppState>) -> Result<VoiceStatus, String> {
    let dir = models_dir(&state);
    std::fs::create_dir_all(&dir).map_err(err)?;
    let path = voice::whisper_model_path(&dir);
    if !path.is_file() {
        let client = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(10))
            .build()
            .map_err(err)?;
        let mut resp = client
            .get(voice::WHISPER_URL)
            .send()
            .await
            .map_err(|e| format!("Downloading the Whisper model failed: {e}"))?
            .error_for_status()
            .map_err(|e| format!("The Whisper model is not available: {e}"))?;
        let total = resp.content_length();
        let part = path.with_extension("part");
        let mut file = std::fs::File::create(&part).map_err(err)?;
        let mut done = 0u64;
        let mut last = 0u64;
        while let Some(chunk) = resp.chunk().await.map_err(err)? {
            use std::io::Write;
            file.write_all(&chunk).map_err(err)?;
            done += chunk.len() as u64;
            if done - last > 2_000_000 {
                last = done;
                let _ = app.emit("whisper-download-progress", DownloadProgress { done, total });
            }
        }
        drop(file);
        std::fs::rename(&part, &path).map_err(err)?;
        tracing::info!(bytes = done, "whisper model downloaded");
    }
    Ok(voice_status(state))
}
