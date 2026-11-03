//! The video overview of an exported guide (docs/plan-video.md): captions from the local model
//! (or the step titles), then `overview.mp4` made by the bundled ffmpeg.

use super::err;
use crate::AppState;
use handoff_export::follow::{read_guide, Guide};
use handoff_export::video::{self, captions, Estimate, Length};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, State};

/// Progress for the export panel: "Writing captions…", then "Making the video: step 4 of 12".
#[derive(Debug, Clone, Serialize)]
pub struct VideoProgress {
    pub dir: String,
    pub phase: &'static str,
    pub step: usize,
    pub steps: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Overview {
    pub path: String,
    /// One per step of the guide, as shown in the video.
    pub captions: Vec<CaptionRow>,
    /// The model that wrote the captions; `None` when they are the step titles or were edited.
    pub model: Option<String>,
    /// How many of the captions the model wrote; the others are step titles.
    pub from_model: usize,
    pub length: Length,
    /// How long the video is.
    pub secs: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct CaptionRow {
    pub title: String,
    pub caption: String,
}

/// The bundled ffmpeg: Tauri puts it beside the app's own executable. It is called
/// handoff-ffmpeg because on Linux that is /usr/bin, where a system ffmpeg may already be.
fn ffmpeg() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(err)?;
    let name = if cfg!(windows) { "handoff-ffmpeg.exe" } else { "handoff-ffmpeg" };
    let path = exe.parent().map(|d| d.join(name)).ok_or("no folder for the app")?;
    if !path.exists() {
        return Err("The video encoder is missing from this copy of Handoff. Reinstall Handoff to make videos.".into());
    }
    Ok(path)
}

fn guide_in(dir: &str) -> Result<Guide, String> {
    let guide = read_guide(Path::new(dir)).map_err(err)?;
    if !guide.pack.is_empty() {
        return Err("This is a handover pack: make a video of each guide in it instead.".into());
    }
    Ok(guide)
}

fn rows(guide: &Guide, caps: &[String]) -> Vec<CaptionRow> {
    guide
        .pages
        .iter()
        .zip(caps)
        .map(|(p, c)| CaptionRow { title: p.choices.first().map(|s| s.title.clone()).unwrap_or_default(), caption: c.clone() })
        .collect()
}

/// Captions from the local model for the steps whose titles are too long to show as they are,
/// checked; indexed by page, `None` where the title is used. No model call when every title is
/// short enough, or when there is no model.
async fn from_model(state: &State<'_, AppState>, guide: &Guide) -> (Vec<Option<String>>, Option<String>, usize) {
    let mut out: Vec<Option<String>> = vec![None; guide.pages.len()];
    let long = captions::to_shorten(guide);
    if long.is_empty() {
        return (out, None, 0);
    }
    let preferred = state.store.lock().unwrap().setting("model").ok().flatten();
    let Some(engine) = handoff_analyze::llm::engine::choose(preferred.as_deref()).await else {
        return (out, None, 0);
    };
    for chunk in long.chunks(captions::PER_CALL) {
        let prompt = captions::user_prompt(guide, chunk);
        match engine.chat_json(captions::SYSTEM, &prompt).await {
            Ok(v) => {
                for (i, c) in captions::parse(&v, guide, chunk) {
                    out[i] = c;
                }
            }
            Err(e) => tracing::warn!(error = %e, "video captions: the model did not answer; using step titles"),
        }
    }
    let written = out.iter().filter(|c| c.is_some()).count();
    tracing::info!(model = %engine.label(), written, shortened = long.len(), steps = guide.pages.len(), "video captions written");
    (out, (written > 0).then(|| engine.label()), written)
}

/// The length asked for, else the one remembered in Settings, else Standard.
fn length_or_setting(state: &State<'_, AppState>, length: Option<String>) -> Length {
    let chosen = length.or_else(|| state.store.lock().unwrap().setting("video_length").ok().flatten());
    Length::parse(chosen.as_deref().unwrap_or(""))
}

async fn render(app: &AppHandle, guide: Guide, caps: Vec<String>, length: Length) -> Result<String, String> {
    let ffmpeg = ffmpeg()?;
    let dir = guide.dir.clone();
    let app = app.clone();
    let path = tauri::async_runtime::spawn_blocking(move || {
        video::make(&guide, &caps, length, &ffmpeg, |step, steps| {
            let _ = app.emit("video-progress", VideoProgress { dir: guide.dir.clone(), phase: "video", step, steps });
        })
    })
    .await
    .map_err(err)?
    .map_err(|e| {
        tracing::warn!(error = %e, dir, "video overview failed");
        err(e)
    })?;
    tracing::info!(path = %path.display(), "video overview made");
    Ok(path.display().to_string())
}

/// Make the video overview of the guide exported to `dir` at `length` (else the remembered
/// one): captions saved with the guide when they still fit its steps, else written now by the
/// local model (or the step titles).
#[tauri::command]
pub async fn make_overview(app: AppHandle, state: State<'_, AppState>, dir: String, length: Option<String>) -> Result<Overview, String> {
    let length = length_or_setting(&state, length);
    let guide = guide_in(&dir)?;
    let gdir = PathBuf::from(&guide.dir);
    let (caps, model, from_model) = match captions::load(&gdir, &guide) {
        Some(saved) => (saved, None, 0),
        None => {
            let _ = app.emit("video-progress", VideoProgress { dir: guide.dir.clone(), phase: "captions", step: 0, steps: guide.pages.len() });
            let (written, model, n) = from_model(&state, &guide).await;
            (captions::complete(&guide, &written), model, n)
        }
    };
    captions::save(&gdir, &guide, &caps, length).map_err(err)?;
    let rows = rows(&guide, &caps);
    let secs = video::estimate(&guide, &caps, length).secs;
    let path = render(&app, guide, caps, length).await?;
    Ok(Overview { path, captions: rows, model, from_model, length, secs })
}

/// The captions of the guide's video, to edit: saved ones, else the step titles.
#[tauri::command]
pub fn overview_captions(dir: String) -> Result<Vec<CaptionRow>, String> {
    let guide = guide_in(&dir)?;
    let caps = captions::load(Path::new(&guide.dir), &guide).unwrap_or_else(|| captions::complete(&guide, &[]));
    Ok(rows(&guide, &caps))
}

/// Save edited captions and make the video again with them, without the model, at `length`
/// (else the length it was made at).
#[tauri::command]
pub async fn remake_overview(app: AppHandle, dir: String, edited: Vec<String>, length: Option<String>) -> Result<Overview, String> {
    let guide = guide_in(&dir)?;
    let length = match length {
        Some(l) => Length::parse(&l),
        None => captions::saved(Path::new(&guide.dir), &guide).map(|s| s.length).unwrap_or_default(),
    };
    if edited.len() != guide.pages.len() {
        return Err("The guide's steps have changed: make the video again from the start.".into());
    }
    // An emptied caption goes back to the step's title.
    let caps: Vec<String> = edited
        .iter()
        .zip(&guide.pages)
        .map(|(c, p)| {
            let c = c.trim();
            if c.is_empty() { captions::fallback(p.choices.first().map(|s| s.title.as_str()).unwrap_or("")) } else { c.to_string() }
        })
        .collect();
    captions::save(Path::new(&guide.dir), &guide, &caps, length).map_err(err)?;
    let rows = rows(&guide, &caps);
    let secs = video::estimate(&guide, &caps, length).secs;
    let path = render(&app, guide, caps, length).await?;
    Ok(Overview { path, captions: rows, model: None, from_model: 0, length, secs })
}

/// How long the video would be at `length`, and how many steps it would show, before making it.
/// With the captions saved with the guide, else the step titles (the model's shorter captions
/// can make it a little shorter).
#[tauri::command]
pub fn overview_estimate(dir: String, length: String) -> Result<Estimate, String> {
    let guide = guide_in(&dir)?;
    let caps = captions::load(Path::new(&guide.dir), &guide).unwrap_or_else(|| captions::complete(&guide, &[]));
    Ok(video::estimate(&guide, &caps, Length::parse(&length)))
}

/// The guide's video, if it has one.
#[tauri::command]
pub fn overview_of(dir: String) -> Option<String> {
    let p = Path::new(&dir).join(video::FILE);
    p.exists().then(|| p.display().to_string())
}

/// Play the guide's video in the computer's own player.
#[tauri::command]
pub fn play_overview(dir: String) -> Result<(), String> {
    let p = Path::new(&dir).join(video::FILE);
    if !p.exists() {
        return Err("This guide has no video yet.".into());
    }
    tauri_plugin_opener::open_path(&p, None::<&str>).map_err(err)
}
