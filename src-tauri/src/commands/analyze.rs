use super::err;
use crate::state::AppState;
use handoff_analyze::llm::ollama::DEFAULT_BASE;
use handoff_analyze::llm::prompts::{
    detour_user_prompt, parse_detours, parse_detours_each, parse_step, parse_summary,
    step_material, step_user_prompt, summary_user_prompt_with_notes, pick_detours, ungrounded,
    without_purpose, StepContext, DETOUR_EACH_SYSTEM, DETOUR_SYSTEM, STEP_SYSTEM, SUMMARY_SYSTEM,
};
use handoff_analyze::llm::catalog::{self, CATALOG};
use handoff_analyze::llm::{pick_model, Ollama};
use handoff_analyze::segment::{looks_like_detour, template_description};
use handoff_analyze::{ocr, segment, SegmentConfig};
use handoff_export::{ExportInput, ExportResult};
use handoff_store::{Event, Frame, NewStep, Note, Run, Step, Task};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Debug, Clone, Serialize)]
pub struct OllamaStatus {
    pub reachable: bool,
    pub models: Vec<String>,
    /// The model guides are written with: an Ollama model's name, or `apple-on-device`.
    pub selected: Option<String>,
    pub error: Option<String>,
    /// Suggested models, with whether each is already installed.
    pub catalog: Vec<CatalogEntry>,
    /// Apple's on-device model on this Mac.
    pub apple: handoff_analyze::llm::apple::AppleStatus,
    /// Why it cannot be used, when it cannot.
    pub apple_note: Option<&'static str>,
    /// This computer's memory, in GB.
    pub memory_gb: Option<u64>,
    /// The model suggested for this computer.
    pub recommended: handoff_analyze::llm::catalog::Recommendation,
}

#[derive(Debug, Clone, Serialize)]
pub struct CatalogEntry {
    pub name: &'static str,
    pub size_bytes: u64,
    pub note: &'static str,
    pub installed: bool,
}

fn catalog_for(installed: &[String]) -> Vec<CatalogEntry> {
    CATALOG
        .iter()
        .map(|m| CatalogEntry {
            name: m.name,
            size_bytes: m.size_bytes,
            note: m.note,
            installed: catalog::is_installed(m.name, installed),
        })
        .collect()
}

/// Download progress for one model, pushed to the UI as `model-pull-progress`.
#[derive(Debug, Clone, Serialize)]
pub struct PullStatus {
    pub model: String,
    pub status: String,
    pub completed: Option<u64>,
    pub total: Option<u64>,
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

/// Clicks per step whose target text is read; more add time without telling the model more.
const MAX_CLICK_LABELS: usize = 6;

fn models_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.state::<AppState>().data_dir.join("models"))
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
    use handoff_analyze::llm::{apple, catalog as cat};
    let preferred = state.store.lock().unwrap().setting("model").map_err(err)?;
    let apple_status = apple::status();
    let memory = cat::memory_bytes();
    let base = OllamaStatus {
        reachable: false,
        models: Vec::new(),
        selected: None,
        error: None,
        catalog: catalog_for(&[]),
        apple: apple_status,
        apple_note: apple_status.explain(),
        memory_gb: memory.map(|b| (b as f64 / (1u64 << 30) as f64).round() as u64),
        recommended: cat::recommend(memory, apple_status == apple::AppleStatus::Available),
    };
    let mut status = match Ollama::new(DEFAULT_BASE).models().await {
        Ok(models) => OllamaStatus { reachable: true, catalog: catalog_for(&models), models, ..base },
        Err(e) => OllamaStatus { error: Some(e.to_string()), ..base },
    };
    // The same choice the guide writer makes.
    let apple_ok = apple_status == apple::AppleStatus::Available;
    status.selected = if preferred.as_deref() == Some(apple::APPLE_MODEL) && apple_ok {
        Some(apple::APPLE_MODEL.to_string())
    } else {
        pick_model(&status.models, preferred.as_deref().filter(|p| *p != apple::APPLE_MODEL))
            .or_else(|| apple_ok.then(|| apple::APPLE_MODEL.to_string()))
    };
    Ok(status)
}

/// Download a model through Ollama, streaming progress as `model-pull-progress`, then make it
/// the model used for descriptions.
#[tauri::command]
pub async fn pull_model(
    app: AppHandle,
    state: State<'_, AppState>,
    model: String,
) -> Result<OllamaStatus, String> {
    let model = model.trim().to_string();
    if model.is_empty() {
        return Err("Name a model to download.".into());
    }
    tracing::info!(model = %model, "pulling model");
    Ollama::new(DEFAULT_BASE)
        .pull(&model, |p| {
            let _ = app.emit(
                "model-pull-progress",
                PullStatus {
                    model: model.clone(),
                    status: p.status.clone(),
                    completed: p.completed,
                    total: p.total,
                },
            );
        })
        .await
        .map_err(err)?;
    state
        .store
        .lock()
        .unwrap()
        .set_setting("model", &model)
        .map_err(err)?;
    tracing::info!(model = %model, "model ready");
    ollama_status(state).await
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
    notes: Vec<Note>,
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
        notes: store.notes(run_id).map_err(err)?,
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
            let result = tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<ocr::Reading> {
                let img = image::open(&path)?.to_rgba8();
                engine.read(&img)
            })
            .await
            .map_err(err)?;
            match result {
                Ok(reading) => {
                    // Where the text holds a personal detail, the screenshot is blurred in
                    // exports (Review shows each, to undo).
                    const PAD: i32 = 4;
                    let masks: Vec<(i32, i32, u32, u32, &str)> = reading
                        .pieces
                        .iter()
                        .filter_map(|p| {
                            let what = handoff_analyze::redact::sensitive(&p.text)?;
                            Some((p.x - PAD, p.y - PAD, p.w + 2 * PAD as u32, p.h + 2 * PAD as u32, what))
                        })
                        .collect();
                    let store = state.store.lock().unwrap();
                    store.set_frame_ocr(frame_id, &reading.text).map_err(err)?;
                    if !masks.is_empty() {
                        store.add_frame_masks(frame_id, &masks).map_err(err)?;
                        tracing::info!(frame = frame_id, areas = masks.len(), "personal details found to blur");
                    }
                    drop(store);
                    data.frames[i].ocr_text = Some(reading.text);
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

    // 2b. What was clicked: the control as capture named it, else the text under the click read
    // from the frame taken just after it (when text recognition is installed).
    let engine = if ocr::models_present(&dir) { Some(load_ocr(&state, &dir)?) } else { None };
    let mut clicked: Vec<Vec<String>> = Vec::with_capacity(segs.len());
    for (i, seg) in segs.iter().enumerate() {
        emit_progress(&app, run_id, "clicks", i, segs.len(), "Reading what was clicked");
        let mut labels = Vec::new();
        for c in seg.clicks.iter().take(MAX_CLICK_LABELS) {
            if let Some(t) = &c.target {
                labels.push(t.clone());
                continue;
            }
            let Some(engine) = engine.clone() else {
                labels.push(String::new());
                continue;
            };
            let job = data
                .frames
                .iter()
                .filter(|f| !f.deleted && f.ts >= c.ts && f.ts - c.ts <= 1500)
                .min_by_key(|f| f.ts)
                .and_then(|f| f.to_image_point(c.x, c.y).map(|p| (data.run_dir.join(&f.path), p)));
            let text = match job {
                Some((path, (x, y))) => tauri::async_runtime::spawn_blocking(move || {
                    image::open(&path)
                        .map_err(anyhow::Error::from)
                        .and_then(|img| engine.text_near(&img.to_rgba8(), x, y))
                        .unwrap_or_default()
                })
                .await
                .map_err(err)?,
                None => String::new(),
            };
            labels.push(text);
        }
        clicked.push(labels);
    }

    // 3. Describe
    let model = handoff_analyze::llm::engine::choose(data.preferred_model.as_deref()).await;
    if model.is_none() {
        tracing::info!("no local model, using template descriptions");
    }
    let total = segs.len();
    let mut steps: Vec<NewStep> = Vec::with_capacity(total);
    for (i, seg) in segs.iter().enumerate() {
        let (mut title, mut detail) = template_description(seg);
        let mut confidence = None;
        let mut unclear = false;
        let mut part_of_task: Option<bool> = None;
        let notes: Vec<String> = data
            .notes
            .iter()
            .filter(|n| n.covers(seg.start, seg.end))
            .map(|n| n.text.clone())
            .collect();
        if let Some(model) = &model {
            emit_progress(&app, run_id, "describe", i, total, format!("Describing step {} of {total} with {}", i + 1, model.label()));
            // The model only ever sees redacted text: whatever it reads it may repeat in a
            // step, and steps go into the guide.
            let ocr_before = handoff_analyze::redact::scrub(&frame_text(seg.frame_ids.first().copied()));
            let ocr_after =
                handoff_analyze::redact::scrub(&frame_text(seg.representative.or(seg.frame_ids.last().copied())));
            let typed = if data.typed_on && !seg.typed.is_empty() {
                Some(handoff_analyze::redact::scrub_typed(&seg.typed.join(""), &ocr_before))
            } else {
                None
            };
            let ctx = StepContext {
                idx: i,
                total,
                task: &data.task.name,
                app: &seg.app,
                title: &seg.title,
                clicks: seg.clicks.len(),
                clicked: &clicked[i],
                shortcuts: &seg.shortcuts,
                scrolls: &seg.scrolls,
                typed: typed.as_deref(),
                key_count: seg.key_count,
                duration_ms: seg.duration_ms(),
                ocr_before: &ocr_before,
                ocr_after: &ocr_after,
                notes: &notes,
            };
            match model
                .chat_json(STEP_SYSTEM, &step_user_prompt(&ctx))
                .await
            {
                Ok(v) => {
                    let parsed = parse_step(&v);
                    let parsed = match parsed {
                        Some(d) if ungrounded(&d, &step_material(&ctx)).is_some() => {
                            tracing::info!(step = i, "model named things not in the recording; using the plain title");
                            // The word can be private screen text: only at debug level.
                            tracing::debug!(step = i, word = ?ungrounded(&d, &step_material(&ctx)), title = %d.title, detail = %d.detail, "ungrounded step");
                            None
                        }
                        other => other,
                    };
                    // The verdict counts even when the wording is not used.
                    part_of_task = parse_step(&v).and_then(|d| d.part_of_task);
                    // Below 0.5: the model could not tell why the step is done, and no note says.
                    if notes.is_empty() && parse_step(&v).and_then(|d| d.why_clear) == Some(false) {
                        unclear = true;
                    }
                    if let Some(d) = parsed {
                        title = d.title;
                        detail = d.detail;
                        if !d.inputs.is_empty() {
                            if !detail.is_empty() && !detail.ends_with('.') {
                                detail.push('.');
                            }
                            detail.push_str(&format!(" Values used: {}.", d.inputs.join(", ")));
                            detail = detail.trim().to_string();
                        }
                        confidence = Some(if unclear { 0.4 } else { 0.7 });
                    }
                }
                Err(e) => tracing::warn!(step = i, error = %e, "model description failed"),
            }
        }
        // A note about the step makes it part of the task; otherwise the model's verdict, and
        // without one, the shape of the run.
        let detour = notes.is_empty()
            && match part_of_task {
                Some(part) => !part,
                None => looks_like_detour(seg, &segs, &data.task.name),
            };
        steps.push(NewStep {
            idx: i as i64,
            started_at: seg.start,
            ended_at: seg.end,
            app: seg.app.clone(),
            title,
            description: detail,
            frame_id: seg.representative,
            confidence,
            detour,
        });
    }

    // 3b. Detours, judged over the whole run (per step, a small model links anything to the
    // task): two questions to the model and the run's shape, and a step is a detour when two of
    // the three agree. A step with a note never is.
    if let (Some(model), true) = (&model, steps.len() >= 3) {
        emit_progress(&app, run_id, "detours", total, total, "Checking for detours");
        let noted: Vec<bool> = segs
            .iter()
            .map(|seg| data.notes.iter().any(|n| n.covers(seg.start, seg.end)))
            .collect();
        let list: Vec<(String, String, String)> = segs
            .iter()
            .zip(&steps)
            .map(|(seg, s)| (seg.app.clone(), seg.title.clone(), without_purpose(&s.title).to_string()))
            .collect();
        let prompt = detour_user_prompt(&data.task.name, &list, &noted);
        let listed = match model.chat_json_at(DETOUR_SYSTEM, &prompt, 0.0).await {
            Ok(v) => parse_detours(&v, steps.len()),
            Err(e) => {
                tracing::warn!(error = %e, "detour list failed");
                Vec::new()
            }
        };
        let each = match model.chat_json_at(DETOUR_EACH_SYSTEM, &prompt, 0.0).await {
            Ok(v) => parse_detours_each(&v, steps.len()),
            Err(e) => {
                tracing::warn!(error = %e, "detour check failed");
                Vec::new()
            }
        };
        let shape: Vec<usize> = (0..segs.len())
            .filter(|&i| looks_like_detour(&segs[i], &segs, &data.task.name))
            .collect();
        let picked = pick_detours(&[listed.clone(), each.clone(), shape.clone()], steps.len());
        for (i, s) in steps.iter_mut().enumerate() {
            s.detour = picked.contains(&i) && !noted[i];
        }
        tracing::info!(run = run_id, listed = listed.len(), each = each.len(), shape = shape.len(), detours = picked.len(), "detours checked");
    }

    // 4. Summary
    if let (Some(model), false) = (&model, steps.is_empty()) {
        emit_progress(&app, run_id, "summary", total, total, "Writing the introduction");
        // Detours stay out of the summary, as they stay out of the guide.
        let titles: Vec<(String, String)> = steps
            .iter()
            .filter(|s| !s.detour)
            .map(|s| (s.title.clone(), s.description.clone()))
            .collect();
        let notes: Vec<String> = data.notes.iter().map(|n| n.text.clone()).collect();
        match model
            .chat_json(SUMMARY_SYSTEM, &summary_user_prompt_with_notes(&data.task.name, &titles, &notes))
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
    tracing::info!(run = run_id, steps = steps.len(), model = ?model.as_ref().map(|m| m.label()), "analysis complete");
    store.steps(run_id).map_err(err)
}

#[tauri::command]
pub fn list_steps(state: State<AppState>, run_id: i64) -> Result<Vec<Step>, String> {
    state.store.lock().unwrap().steps(run_id).map_err(err)
}

/// Put a step into the guide, leave it out, or (`keep: null`) go back to the suggestion.
#[tauri::command]
pub fn set_step_keep(
    state: State<AppState>,
    run_id: i64,
    step_id: i64,
    keep: Option<bool>,
) -> Result<Vec<Step>, String> {
    let store = state.store.lock().unwrap();
    store.set_step_keep(step_id, keep).map_err(err)?;
    store.steps(run_id).map_err(err)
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

/// Swap two steps' places in the guide.
#[tauri::command]
pub fn swap_steps(state: State<AppState>, run_id: i64, a: i64, b: i64) -> Result<Vec<Step>, String> {
    let mut store = state.store.lock().unwrap();
    store.swap_steps(a, b).map_err(err)?;
    store.steps(run_id).map_err(err)
}

/// Fold the step `gone` into `keep` (its neighbour in the guide).
#[tauri::command]
pub fn merge_steps(state: State<AppState>, run_id: i64, keep: i64, gone: i64) -> Result<Vec<Step>, String> {
    let mut store = state.store.lock().unwrap();
    store.merge_steps(keep, gone).map_err(err)?;
    store.steps(run_id).map_err(err)
}

/// Split a step at one of its screenshots: a new step starts there and shows it.
#[tauri::command]
pub fn split_step(state: State<AppState>, run_id: i64, step_id: i64, frame_id: i64) -> Result<Vec<Step>, String> {
    let mut store = state.store.lock().unwrap();
    let frame = store
        .frames(run_id)
        .map_err(err)?
        .into_iter()
        .find(|f| f.id == frame_id)
        .ok_or("That screenshot is no longer in the recording.")?;
    store.split_step(step_id, frame.ts, Some(frame.id)).map_err(err)?;
    store.steps(run_id).map_err(err)
}

/// Show another of the step's screenshots in the guide.
#[tauri::command]
pub fn set_step_frame(state: State<AppState>, run_id: i64, step_id: i64, frame_id: i64) -> Result<Vec<Step>, String> {
    let store = state.store.lock().unwrap();
    if !store.frames(run_id).map_err(err)?.iter().any(|f| f.id == frame_id) {
        return Err("That screenshot is no longer in the recording.".into());
    }
    store.set_step_frame(step_id, frame_id).map_err(err)?;
    store.steps(run_id).map_err(err)
}

/// Keep a crop and drawn boxes and arrows for the step's screenshot (`None` clears them).
#[tauri::command]
pub fn set_step_markup(
    state: State<AppState>,
    run_id: i64,
    step_id: i64,
    markup: Option<handoff_store::Markup>,
) -> Result<Vec<Step>, String> {
    let store = state.store.lock().unwrap();
    store.set_step_markup(step_id, markup.as_ref()).map_err(err)?;
    store.steps(run_id).map_err(err)
}

/// Write the guide folder for a run into `dest`, in the brand `brand` (a preset's id), else the
/// default preset.
#[tauri::command]
pub fn export_run(
    state: State<AppState>,
    run_id: i64,
    dest: String,
    include_typed: bool,
    brand: Option<i64>,
) -> Result<ExportResult, String> {
    let store = state.store.lock().unwrap();
    let brand = super::brand::resolve(&store, brand);
    write_run(&store, run_id, std::path::Path::new(&dest), include_typed, &brand)
}

/// Write a run's guide folder into `dest` (also used by the handover pack).
pub(crate) fn write_run(
    store: &handoff_store::Store,
    run_id: i64,
    dest: &std::path::Path,
    include_typed: bool,
    brand: &handoff_export::brand::Brand,
) -> Result<ExportResult, String> {
    let run = store.run(run_id).map_err(err)?;
    let task = store.task(run.task_id).map_err(err)?;
    let steps = handoff_export::prepare_steps(store.steps(run_id).map_err(err)?);
    if steps.is_empty() {
        return Err("The guide has no steps to export. Write the guide first, or include a step left out as a detour.".into());
    }
    let durations = store.final_durations(task.id).map_err(err)?;
    let input = ExportInput {
        stats: handoff_analyze::stats(&durations),
        frames: store.frames(run_id).map_err(err)?,
        events: store.events(run_id).map_err(err)?,
        notes: store.notes(run_id).map_err(err)?,
        run_dir: store.run_dir(run_id),
        masks: store.frame_masks(run_id).map_err(err)?,
        task,
        run,
        steps,
        include_typed,
        brand: brand.clone(),
    };
    let result = handoff_export::export(&input, dest).map_err(err)?;
    tracing::info!(run = run_id, images = result.images, "exported");
    Ok(result)
}
