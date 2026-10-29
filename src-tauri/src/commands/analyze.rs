use super::err;
use crate::state::AppState;
use handoff_analyze::llm::ollama::DEFAULT_BASE;
use handoff_analyze::llm::prompts::{
    parse_step, parse_summary, step_user_prompt, summary_user_prompt, StepContext, STEP_SYSTEM,
    SUMMARY_SYSTEM,
};
use handoff_analyze::llm::{pick_model, Ollama};
use handoff_analyze::segment::template_description;
use handoff_analyze::{ocr, segment, SegmentConfig};
use handoff_export::{ExportInput, ExportResult};
use handoff_store::{Event, Frame, NewStep, Run, Step, Task};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Debug, Clone, Serialize)]
pub struct OllamaStatus {
    pub reachable: bool,
    pub models: Vec<String>,
    pub selected: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OcrStatus {
    pub ready: bool,
    pub dir: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub run_id: i64,
    pub phase: String,
    pub done: usize,
    pub total: usize,
    pub message: String,
}

fn models_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(err)?.join("models"))
}

fn emit_progress(app: &AppHandle, run_id: i64, phase: &str, done: usize, total: usize, message: impl Into<String>) {
    let _ = app.emit(
        "analyze-progress",
        Progress {
            run_id,
            phase: phase.into(),
            done,
            total,
            message: message.into(),
        },
    );
}

#[tauri::command]
pub async fn ollama_status(state: State<'_, AppState>) -> Result<OllamaStatus, String> {
    let preferred = state.store.lock().unwrap().setting("model").map_err(err)?;
    match Ollama::new(DEFAULT_BASE).models().await {
        Ok(models) => Ok(OllamaStatus {
            reachable: true,
            selected: pick_model(&models, preferred.as_deref()),
            models,
            error: None,
        }),
        Err(e) => Ok(OllamaStatus {
            reachable: false,
            models: Vec::new(),
            selected: None,
            error: Some(e.to_string()),
        }),
    }
}

#[tauri::command]
pub fn ocr_status(app: AppHandle) -> Result<OcrStatus, String> {
    let dir = models_dir(&app)?;
    Ok(OcrStatus {
        ready: ocr::models_present(&dir),
        dir: dir.display().to_string(),
    })
}

#[tauri::command]
pub async fn download_ocr_models(app: AppHandle) -> Result<OcrStatus, String> {
    let dir = models_dir(&app)?;
    ocr::download_models(&dir).await.map_err(err)?;
    Ok(OcrStatus {
        ready: ocr::models_present(&dir),
        dir: dir.display().to_string(),
    })
}

fn load_ocr(state: &AppState, dir: &std::path::Path) -> Result<Arc<ocr::Ocr>, String> {
    let mut slot = state.ocr.lock().unwrap();
    if let Some(o) = slot.as_ref() {
        return Ok(o.clone());
    }
    let o = Arc::new(ocr::Ocr::load(dir).map_err(err)?);
    *slot = Some(o.clone());
    Ok(o)
}

struct RunData {
    run: Run,
    task: Task,
    frames: Vec<Frame>,
    events: Vec<Event>,
    run_dir: PathBuf,
    preferred_model: Option<String>,
    typed_on: bool,
}

fn load_run(state: &AppState, run_id: i64) -> Result<RunData, String> {
    let store = state.store.lock().unwrap();
    let run = store.run(run_id).map_err(err)?;
    Ok(RunData {
        task: store.task(run.task_id).map_err(err)?,
        frames: store.frames(run_id).map_err(err)?,
        events: store.events(run_id).map_err(err)?,
        run_dir: store.run_dir(run_id),
        preferred_model: store.setting("model").map_err(err)?,
        typed_on: store
            .setting("capture_typed_text")
            .map_err(err)?
            .as_deref()
            == Some("true"),
        run,
    })
}

/// OCR the frames that have no text yet, segment the run into steps, describe each step with
/// the local model when one is available, and store the steps.
#[tauri::command]
pub async fn analyze_run(
    app: AppHandle,
    state: State<'_, AppState>,
    run_id: i64,
) -> Result<Vec<Step>, String> {
    let mut data = load_run(&state, run_id)?;
    let Some(run_end) = data.run.ended_at else {
        return Err("Stop the recording before writing the guide.".into());
    };

    // 1. OCR
    let dir = models_dir(&app)?;
    if ocr::models_present(&dir) {
        let engine = load_ocr(&state, &dir)?;
        let todo: Vec<(usize, i64, PathBuf)> = data
            .frames
            .iter()
            .enumerate()
            .filter(|(_, f)| f.ocr_text.is_none())
            .map(|(i, f)| (i, f.id, data.run_dir.join(&f.path)))
            .collect();
        let total = todo.len();
        for (n, (i, frame_id, path)) in todo.into_iter().enumerate() {
            emit_progress(&app, run_id, "ocr", n, total, "Reading text on the screenshots");
            let engine = engine.clone();
            let result = tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<String> {
                let img = image::open(&path)?.to_rgba8();
                engine.text(&img)
            })
            .await
            .map_err(err)?;
            match result {
                Ok(text) => {
                    state
                        .store
                        .lock()
                        .unwrap()
                        .set_frame_ocr(frame_id, &text)
                        .map_err(err)?;
                    data.frames[i].ocr_text = Some(text);
                }
                Err(e) => tracing::warn!(frame = frame_id, error = %e, "ocr failed"),
            }
        }
    } else {
        tracing::info!("ocr models not downloaded, skipping text recognition");
    }

    // 2. Segment
    let segs = segment(&data.frames, &data.events, run_end, &SegmentConfig::default());
    let frame_text = |id: Option<i64>| -> String {
        id.and_then(|id| data.frames.iter().find(|f| f.id == id))
            .and_then(|f| f.ocr_text.clone())
            .unwrap_or_default()
    };

    // 3. Describe
    let ollama = Ollama::new(DEFAULT_BASE);
    let model = match ollama.models().await {
        Ok(models) => pick_model(&models, data.preferred_model.as_deref()),
        Err(e) => {
            tracing::info!(error = %e, "ollama unavailable, using template descriptions");
            None
        }
    };
    let total = segs.len();
    let mut steps: Vec<NewStep> = Vec::with_capacity(total);
    for (i, seg) in segs.iter().enumerate() {
        let (mut title, mut detail) = template_description(seg);
        let mut confidence = None;
        if let Some(model) = &model {
            emit_progress(&app, run_id, "describe", i, total, format!("Describing step {} of {total} with {model}", i + 1));
            let typed = if data.typed_on && !seg.typed.is_empty() {
                Some(seg.typed.join(" "))
            } else {
                None
            };
            let ocr_before = frame_text(seg.frame_ids.first().copied());
            let ocr_after = frame_text(seg.representative.or(seg.frame_ids.last().copied()));
            let ctx = StepContext {
                idx: i,
                total,
                task: &data.task.name,
                app: &seg.app,
                title: &seg.title,
                clicks: seg.clicks.len(),
                shortcuts: &seg.shortcuts,
                typed: typed.as_deref(),
                key_count: seg.key_count,
                duration_ms: seg.duration_ms(),
                ocr_before: &ocr_before,
                ocr_after: &ocr_after,
            };
            match ollama
                .chat_json(model, STEP_SYSTEM, &step_user_prompt(&ctx), &[])
                .await
            {
                Ok(v) => {
                    if let Some(d) = parse_step(&v) {
                        title = d.title;
                        detail = d.detail;
                        if !d.inputs.is_empty() {
                            if !detail.is_empty() && !detail.ends_with('.') {
                                detail.push('.');
                            }
                            detail.push_str(&format!(" Values used: {}.", d.inputs.join(", ")));
                            detail = detail.trim().to_string();
                        }
                        confidence = Some(0.7);
                    }
                }
                Err(e) => tracing::warn!(step = i, error = %e, "model description failed"),
            }
        }
        steps.push(NewStep {
            idx: i as i64,
            started_at: seg.start,
            ended_at: seg.end,
            app: seg.app.clone(),
            title,
            description: detail,
            frame_id: seg.representative,
            confidence,
        });
    }

    // 4. Summary
    if let (Some(model), false) = (&model, steps.is_empty()) {
        emit_progress(&app, run_id, "summary", total, total, "Writing the introduction");
        let titles: Vec<(String, String)> = steps
            .iter()
            .map(|s| (s.title.clone(), s.description.clone()))
            .collect();
        match ollama
            .chat_json(model, SUMMARY_SYSTEM, &summary_user_prompt(&data.task.name, &titles), &[])
            .await
        {
            Ok(v) => {
                if let Some(s) = parse_summary(&v) {
                    state
                        .store
                        .lock()
                        .unwrap()
                        .set_run_summary(run_id, Some(&s.summary), &s.prerequisites)
                        .map_err(err)?;
                }
            }
            Err(e) => tracing::warn!(error = %e, "summary failed"),
        }
    }

    // 5. Save
    let mut store = state.store.lock().unwrap();
    store.replace_steps(run_id, &steps).map_err(err)?;
    emit_progress(&app, run_id, "done", total, total, "Guide ready");
    tracing::info!(run = run_id, steps = steps.len(), model = ?model, "analysis complete");
    store.steps(run_id).map_err(err)
}

#[tauri::command]
pub fn list_steps(state: State<AppState>, run_id: i64) -> Result<Vec<Step>, String> {
    state.store.lock().unwrap().steps(run_id).map_err(err)
}

#[tauri::command]
pub fn update_step(
    state: State<AppState>,
    run_id: i64,
    step_id: i64,
    title: String,
    description: String,
) -> Result<Vec<Step>, String> {
    let store = state.store.lock().unwrap();
    store
        .update_step_text(step_id, title.trim(), description.trim())
        .map_err(err)?;
    store.steps(run_id).map_err(err)
}

/// Write the guide folder for a run into `dest`.
#[tauri::command]
pub fn export_run(
    state: State<AppState>,
    run_id: i64,
    dest: String,
    include_typed: bool,
) -> Result<ExportResult, String> {
    let store = state.store.lock().unwrap();
    let run = store.run(run_id).map_err(err)?;
    let task = store.task(run.task_id).map_err(err)?;
    let steps = store.steps(run_id).map_err(err)?;
    if steps.is_empty() {
        return Err("Write the guide first, then export it.".into());
    }
    let durations = store.final_durations(task.id).map_err(err)?;
    let input = ExportInput {
        stats: handoff_analyze::stats(&durations),
        frames: store.frames(run_id).map_err(err)?,
        events: store.events(run_id).map_err(err)?,
        run_dir: store.run_dir(run_id),
        task,
        run,
        steps,
        include_typed,
    };
    let result = handoff_export::export(&input, std::path::Path::new(&dest)).map_err(err)?;
    tracing::info!(run = run_id, dir = %result.dir, "exported");
    Ok(result)
}
