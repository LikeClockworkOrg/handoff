//! A task's procedure, built from all its runs (docs/plan-procedures.md): the steps they share,
//! the steps only some have and when, the alternatives, and questions about what is unexplained.

use super::err;
use crate::state::AppState;
use handoff_analyze::llm::prompts::{
    parse_procedure_step, procedure_material, procedure_step_prompt, StepVariant, PROCEDURE_STEP_SYSTEM,
};
use handoff_analyze::procedure::{self, Fix, Procedure, Question, RunStep, RunSteps};
use handoff_capture::now_ms;
use handoff_export::procedure::{export_procedure as write_folder, ProcedureInput, StepImage};
use handoff_export::ExportResult;
use handoff_store::{Note, Store};
use serde::Serialize;
use std::collections::HashMap;
use tauri::{AppHandle, Emitter, State};

/// Recordings needed before a procedure says anything a single run does not.
const MIN_RUNS: usize = 2;

#[derive(Debug, Clone, Serialize)]
pub struct ProcedureView {
    pub procedure: Option<Procedure>,
    /// Runs with a written guide, which a procedure can be built from.
    pub runs_ready: usize,
    /// Finished runs still without a guide.
    pub runs_unwritten: usize,
    /// Run id -> "30 Oct".
    pub run_dates: HashMap<i64, String>,
    /// Step index -> screenshot file, for thumbnails.
    pub thumbs: HashMap<usize, String>,
    /// Built from fewer or other runs than there are now.
    pub stale: bool,
    pub usually: Option<String>,
    /// Each run step in the procedure, by id: its run and its own title, for corrections.
    pub members: HashMap<i64, Member>,
    /// The person's corrections, oldest first.
    pub fixes: Vec<FixView>,
    /// Earlier versions of the procedure, newest first, to compare with.
    pub versions: Vec<VersionView>,
}

#[derive(Debug, Clone, Serialize)]
pub struct VersionView {
    pub id: i64,
    /// "30 Sep, 3 recordings".
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Member {
    pub run_id: i64,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FixView {
    pub id: i64,
    /// What the correction did, in words.
    pub label: String,
    pub fix: Fix,
}

#[derive(Debug, Clone, Serialize)]
struct Progress {
    task_id: i64,
    done: usize,
    total: usize,
}

fn date(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|d| d.with_timezone(&chrono::Local).format("%-d %b").to_string())
        .unwrap_or_default()
}

/// Every finished run of the task with a written guide, as the procedure compares them.
fn gather(store: &Store, task_id: i64) -> Result<(Vec<RunSteps>, usize), String> {
    let mut runs = Vec::new();
    let mut unwritten = 0;
    for run in store.runs_for_task(task_id).map_err(err)? {
        // A recording made to check a guide by following it is a test of the guide, not a way
        // the task is done.
        if run.ended_at.is_none() || store.run_follow(run.id).map_err(err)?.is_some() {
            continue;
        }
        match run_steps(store, &run)? {
            Some(r) => runs.push(r),
            None => unwritten += 1,
        }
    }
    Ok((runs, unwritten))
}

/// One finished run as the procedure compares it; `None` when its guide is not written yet.
pub(crate) fn run_steps(store: &Store, run: &handoff_store::Run) -> Result<Option<RunSteps>, String> {
    let steps = handoff_export::prepare_steps(store.steps(run.id).map_err(err)?);
    if steps.is_empty() {
        return Ok(None);
    }
    let frames = store.frames(run.id).map_err(err)?;
    let events = store.events(run.id).map_err(err)?;
    let notes: Vec<Note> = store.notes(run.id).map_err(err)?;
    let titles: HashMap<i64, &str> = frames.iter().map(|f| (f.id, f.window_title.as_str())).collect();
    // Waits: stretches of one to five minutes without input (longer ones are breaks), each
    // counted in the step it began in.
    let mut input_ts: Vec<i64> = events
        .iter()
        .filter(|e| matches!(e.kind.as_str(), "click" | "shortcut" | "keycount" | "typed" | "scroll"))
        .map(|e| e.ts)
        .collect();
    input_ts.sort_unstable();
    let mut waits: HashMap<i64, i64> = HashMap::new();
    for w in input_ts.windows(2) {
        let gap = w[1] - w[0];
        if (procedure::WAIT_FROM_MS..300_000).contains(&gap) {
            if let Some(s) = steps.iter().find(|s| w[0] >= s.started_at && w[0] <= s.ended_at) {
                let e = waits.entry(s.id).or_default();
                *e = (*e).max(gap);
            }
        }
    }
    let steps = steps
        .iter()
        .map(|s| {
            let within = |e: &&handoff_store::Event| e.ts >= s.started_at && e.ts <= s.ended_at;
            RunStep {
                run_id: run.id,
                step_id: s.id,
                started_at: s.started_at,
                ended_at: s.ended_at,
                app: s.app.clone(),
                window_title: s.frame_id.and_then(|f| titles.get(&f)).unwrap_or(&"").to_string(),
                title: s.title.clone(),
                description: s.description.clone(),
                targets: events
                    .iter()
                    .filter(within)
                    .filter(|e| e.kind == "click")
                    .filter_map(|e| handoff_export::click_target(e)?.get("label")?.as_str().map(String::from))
                    .collect(),
                shortcuts: events.iter().filter(within).filter(|e| e.kind == "shortcut").filter_map(|e| e.keys.clone()).collect(),
                notes: notes.iter().filter(|n| n.covers(s.started_at, s.ended_at)).map(|n| n.text.clone()).collect(),
                frame_id: s.frame_id,
                confidence: s.confidence,
                wait_ms: waits.get(&s.id).copied().unwrap_or(0),
            }
        })
        .collect();
    Ok(Some(RunSteps { run_id: run.id, started_at: run.started_at, steps }))
}

/// The task's corrections, oldest first; one that cannot be read is left out.
fn fixes(store: &Store, task_id: i64) -> Result<Vec<(i64, Fix)>, String> {
    Ok(store
        .procedure_fixes(task_id)
        .map_err(err)?
        .into_iter()
        .filter_map(|(id, json)| serde_json::from_str(&json).ok().map(|f| (id, f)))
        .collect())
}

fn fix_label(fix: &Fix, titles: &HashMap<i64, (i64, String)>, dates: &HashMap<i64, String>) -> String {
    let title = |id: &i64| titles.get(id).map(|t| format!("“{}”", t.1)).unwrap_or_else(|| "a step since deleted".into());
    let when = |id: &i64| titles.get(id).and_then(|t| dates.get(&t.0)).map(|d| format!("{d}: ")).unwrap_or_default();
    match fix {
        Fix::Merge { a, b } => format!("{} and {} are one step", title(a), title(b)),
        Fix::Move { step, to: Some(to) } => format!("{}{} moved to {}", when(step), title(step), title(to)),
        Fix::Move { step, to: None } => format!("{}{} is a step of its own", when(step), title(step)),
        Fix::ExcludeRun { run } => format!(
            "The recording of {} left out as unusual",
            dates.get(run).cloned().unwrap_or_else(|| "a deleted run".into())
        ),
    }
}

fn view(store: &Store, task_id: i64) -> Result<ProcedureView, String> {
    let (runs, unwritten) = gather(store, task_id)?;
    let procedure: Option<Procedure> = store
        .procedure(task_id)
        .map_err(err)?
        .and_then(|(_, json)| serde_json::from_str(&json).ok());
    let mut ready: Vec<i64> = runs.iter().map(|r| r.run_id).collect();
    ready.sort_unstable();
    let stale = procedure.as_ref().is_some_and(|p| {
        let mut built: Vec<i64> = p.runs.iter().chain(&p.excluded).copied().collect();
        built.sort_unstable();
        built != ready
    });
    let titles: HashMap<i64, (i64, String)> =
        runs.iter().flat_map(|r| r.steps.iter()).map(|s| (s.step_id, (s.run_id, s.title.clone()))).collect();
    let mut thumbs = HashMap::new();
    if let Some(p) = &procedure {
        for (i, s) in p.steps.iter().enumerate() {
            if let Some((run_id, frame_id)) = s.frame {
                if let Some(f) = store.frames(run_id).map_err(err)?.into_iter().find(|f| f.id == frame_id) {
                    thumbs.insert(i, store.run_dir(run_id).join(&f.path).display().to_string());
                }
            }
        }
    }
    let run_dates = store
        .runs_for_task(task_id)
        .map_err(err)?
        .into_iter()
        .map(|r| (r.id, date(r.started_at)))
        .collect();
    let durations = store.final_durations(task_id).map_err(err)?;
    let fixes = fixes(store, task_id)?
        .into_iter()
        .map(|(id, f)| FixView { id, label: fix_label(&f, &titles, &run_dates), fix: f })
        .collect();
    let members = titles.into_iter().map(|(id, (run_id, title))| (id, Member { run_id, title })).collect();
    // The newest version is the procedure shown; the earlier ones can be compared with it.
    let versions = store
        .procedure_versions(task_id)
        .map_err(err)?
        .into_iter()
        .skip(1)
        .filter_map(|(id, built_at, json)| {
            let p: Procedure = serde_json::from_str(&json).ok()?;
            Some(VersionView { id, label: format!("{}, {} recordings", date(built_at), p.runs.len()) })
        })
        .collect();
    Ok(ProcedureView {
        procedure,
        runs_ready: runs.len(),
        runs_unwritten: unwritten,
        run_dates,
        thumbs,
        stale,
        usually: handoff_analyze::stats(&durations).map(|s| handoff_analyze::duration::summary_line(&s)),
        members,
        fixes,
        versions,
    })
}

/// What changed in the procedure since an earlier version.
#[tauri::command]
pub fn procedure_changes(state: State<AppState>, task_id: i64, version_id: i64) -> Result<Vec<procedure::Change>, String> {
    let store = state.store.lock().unwrap();
    let versions = store.procedure_versions(task_id).map_err(err)?;
    let parse = |json: &str| serde_json::from_str::<Procedure>(json).map_err(err);
    let current = versions.first().ok_or("The procedure has not been built yet.")?;
    let old = versions.iter().find(|v| v.0 == version_id).ok_or("That version is no longer kept.")?;
    Ok(procedure::changes(&parse(&old.2)?, &parse(&current.2)?))
}

#[tauri::command]
pub fn get_procedure(state: State<AppState>, task_id: i64) -> Result<ProcedureView, String> {
    view(&state.store.lock().unwrap(), task_id)
}

/// Build the procedure from every run with a guide, and word it with the local model when one is
/// running (otherwise each step keeps the most common title of its runs).
#[tauri::command]
pub async fn build_procedure(app: AppHandle, state: State<'_, AppState>, task_id: i64) -> Result<ProcedureView, String> {
    rebuild(&app, &state, task_id).await
}

/// Correct the procedure (merge, move, leave a run out) and rebuild it. Steps the correction did
/// not touch keep their wording, so only the changed ones go to the model.
#[tauri::command]
pub async fn correct_procedure(app: AppHandle, state: State<'_, AppState>, task_id: i64, fix: Fix) -> Result<ProcedureView, String> {
    let id = {
        let store = state.store.lock().unwrap();
        if let Fix::ExcludeRun { run } = fix {
            let (runs, _) = gather(&store, task_id)?;
            let left = fixes(&store, task_id)?.into_iter().filter(|(_, f)| matches!(f, Fix::ExcludeRun { .. })).count();
            if !runs.iter().any(|r| r.run_id == run) {
                return Err("That recording is not part of the procedure.".into());
            }
            if runs.len().saturating_sub(left + 1) < MIN_RUNS {
                return Err("A procedure needs at least two recordings; this would leave fewer.".into());
            }
        }
        store.add_procedure_fix(task_id, now_ms(), &serde_json::to_string(&fix).map_err(err)?).map_err(err)?
    };
    tracing::info!(task = task_id, fix = id, "procedure corrected");
    rebuild(&app, &state, task_id).await
}

/// Undo a correction and rebuild.
#[tauri::command]
pub async fn undo_correction(app: AppHandle, state: State<'_, AppState>, task_id: i64, id: i64) -> Result<ProcedureView, String> {
    state.store.lock().unwrap().delete_procedure_fix(task_id, id).map_err(err)?;
    rebuild(&app, &state, task_id).await
}

async fn rebuild(app: &AppHandle, state: &State<'_, AppState>, task_id: i64) -> Result<ProcedureView, String> {
    let (runs, task, preferred, fixes, before) = {
        let store = state.store.lock().unwrap();
        let (runs, _) = gather(&store, task_id)?;
        let before: Option<Procedure> = store
            .procedure(task_id)
            .map_err(err)?
            .and_then(|(_, json)| serde_json::from_str(&json).ok());
        let fixes: Vec<Fix> = fixes(&store, task_id)?.into_iter().map(|(_, f)| f).collect();
        (runs, store.task(task_id).map_err(err)?, store.setting("model").map_err(err)?, fixes, before)
    };
    let mut p = procedure::build(task_id, &runs, &fixes, now_ms());
    if p.runs.len() < MIN_RUNS {
        return Err("A procedure needs at least two recordings of the task with a written guide. Record it again, or write the guide for a recording that has none.".into());
    }
    let by_id: HashMap<i64, &RunStep> = runs.iter().flat_map(|r| r.steps.iter()).map(|s| (s.step_id, s)).collect();

    // A step made of exactly the same run steps as before keeps the model's wording; a new
    // recording or a correction changes only some steps.
    let key = |m: &[i64]| {
        let mut m = m.to_vec();
        m.sort_unstable();
        m
    };
    let mut kept = vec![false; p.steps.len()];
    if let Some(before) = before.filter(|b| b.written) {
        let old: HashMap<Vec<i64>, &procedure::ProcStep> = before.steps.iter().map(|s| (key(&s.members), s)).collect();
        for (i, s) in p.steps.iter_mut().enumerate() {
            if let Some(o) = old.get(&key(&s.members)) {
                s.title = o.title.clone();
                s.description = o.description.clone();
                if s.kind != procedure::Kind::Core && o.kind != procedure::Kind::Core && o.condition.is_some() && s.condition.is_some() {
                    s.condition = o.condition.clone();
                }
                kept[i] = true;
            }
        }
    }

    let model = handoff_analyze::llm::engine::choose(preferred.as_deref()).await;
    if let Some(model) = &model {
        let todo: Vec<usize> = (0..p.steps.len()).filter(|&i| !kept[i]).collect();
        let total = todo.len();
        let of = p.runs.len();
        for (done, &i) in todo.iter().enumerate() {
            let s = &mut p.steps[i];
            let _ = app.emit("procedure-progress", Progress { task_id, done, total });
            let members: Vec<&RunStep> = s.members.iter().filter_map(|id| by_id.get(id).copied()).collect();
            let variants: Vec<StepVariant> = members
                .iter()
                .map(|m| StepVariant { title: &m.title, description: &m.description, clicked: &m.targets, notes: &m.notes })
                .collect();
            let prompt = procedure_step_prompt(&task.name, s.runs.len(), of, &variants);
            let material = procedure_material(&task.name, &variants);
            match model.chat_json_at(PROCEDURE_STEP_SYSTEM, &prompt, 0.2).await {
                Ok(v) => match parse_procedure_step(&v, &material, &s.notes) {
                    Some((d, condition)) => {
                        s.title = d.title;
                        if !d.detail.is_empty() {
                            s.description = d.detail;
                        }
                        // The model may reword the condition from the notes, never remove it.
                        if s.kind != procedure::Kind::Core && condition.is_some() {
                            s.condition = condition;
                        }
                    }
                    None => tracing::info!(step = i, "procedure step kept its run title: the model's wording was not grounded"),
                },
                Err(e) => tracing::warn!(error = %e, "procedure step"),
            }
        }
        p.written = true;
    } else if kept.iter().all(|k| *k) {
        p.written = true;
    }
    let json = serde_json::to_string(&p).map_err(err)?;
    let store = state.store.lock().unwrap();
    store.save_procedure(task_id, p.built_at, &json).map_err(err)?;
    // A version when the steps changed, not for a rebuild that changed nothing.
    let shape = |p: &Procedure| p.steps.iter().map(|s| (s.title.clone(), s.kind, s.members.clone())).collect::<Vec<_>>();
    let last: Option<Procedure> = store
        .procedure_versions(task_id)
        .map_err(err)?
        .first()
        .and_then(|v| serde_json::from_str(&v.2).ok());
    if last.as_ref().map(shape) != Some(shape(&p)) {
        store.add_procedure_version(task_id, p.built_at, &json).map_err(err)?;
    }
    tracing::info!(task = task_id, runs = p.runs.len(), steps = p.steps.len(), written = p.written, "procedure built");
    view(&store, task_id)
}

/// What to ask about the procedure: conditions and alternatives nobody has explained yet.
#[tauri::command]
pub fn procedure_questions(state: State<AppState>, task_id: i64) -> Result<Vec<Question>, String> {
    let store = state.store.lock().unwrap();
    let Some((_, json)) = store.procedure(task_id).map_err(err)? else { return Ok(Vec::new()) };
    let p: Procedure = serde_json::from_str(&json).map_err(err)?;
    let dates: HashMap<i64, String> = store.runs_for_task(task_id).map_err(err)?.into_iter().map(|r| (r.id, date(r.started_at))).collect();
    let skipped = store.skipped_questions(task_id).map_err(err)?;
    Ok(procedure::questions(&p, &dates, 20)
        .into_iter()
        .filter(|q| !skipped.contains(&q.key))
        .take(5)
        .collect())
}

/// The answer becomes a note on the run step the question is about, so the next build has it.
#[tauri::command]
pub fn answer_question(state: State<AppState>, run_id: i64, step_id: i64, text: String, source: String) -> Result<Note, String> {
    if text.trim().is_empty() {
        return Err("The answer is empty.".into());
    }
    if source != "typed" && source != "voice" {
        return Err(format!("Unknown note source {source}."));
    }
    let store = state.store.lock().unwrap();
    let step = store
        .steps(run_id)
        .map_err(err)?
        .into_iter()
        .find(|s| s.id == step_id)
        .ok_or("That step is no longer in the recording.")?;
    store
        .add_note(run_id, now_ms(), step.started_at, step.ended_at, text.trim(), &source)
        .map_err(err)
}

#[tauri::command]
pub fn skip_question(state: State<AppState>, task_id: i64, key: String) -> Result<(), String> {
    state.store.lock().unwrap().skip_question(task_id, &key).map_err(err)
}

/// Write the procedure as a guide folder into `dest`.
#[tauri::command]
pub fn export_procedure(state: State<AppState>, task_id: i64, dest: String, brand: Option<i64>) -> Result<ExportResult, String> {
    let store = state.store.lock().unwrap();
    let brand = super::brand::resolve(&store, brand);
    write_procedure(&store, task_id, std::path::Path::new(&dest), &brand)
}

/// Write the task's procedure as a guide folder into `dest` (also used by the handover pack).
pub(crate) fn write_procedure(store: &Store, task_id: i64, dest: &std::path::Path, brand: &handoff_export::brand::Brand) -> Result<ExportResult, String> {
    let v = view(store, task_id)?;
    let p = v.procedure.ok_or("Build the procedure first.")?;
    let task = store.task(task_id).map_err(err)?;
    let mut images = Vec::with_capacity(p.steps.len());
    for s in &p.steps {
        let image = match s.frame {
            Some((run_id, frame_id)) => {
                let frames = store.frames(run_id).map_err(err)?;
                let events = store.events(run_id).map_err(err)?;
                let steps = store.steps(run_id).map_err(err)?;
                frames.into_iter().find(|f| f.id == frame_id).map(|f| {
                    let span = steps.iter().find(|st| s.members.contains(&st.id)).map(|st| (st.started_at, st.ended_at));
                    let points = span
                        .map(|(a, b)| handoff_export::clicks_in(&events, a, b).iter().filter_map(|e| f.to_image_point(e.x?, e.y?)).collect())
                        .unwrap_or_default();
                    let blur = store
                        .frame_masks(run_id)
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|m| m.active && m.frame_id == f.id)
                        .map(|m| (m.x, m.y, m.w, m.h))
                        .collect();
                    StepImage { src: store.run_dir(run_id).join(&f.path), points, blur }
                })
            }
            None => None,
        };
        images.push(image);
    }
    let run_dates = p.runs.iter().map(|r| v.run_dates.get(r).cloned().unwrap_or_default()).collect();
    let input = handoff_export::procedure::ProcedureInput { task_name: task.name, usually: v.usually, procedure: p, images, run_dates, brand: brand.clone() };
    let input = ProcedureInput { procedure: scrub(input.procedure), ..input };
    let result = write_folder(&input, dest).map_err(err)?;
    tracing::info!(task = task_id, images = result.images, "procedure exported");
    Ok(result)
}

/// The same redaction as a run's export: model-written text and notes' secrets.
fn scrub(mut p: Procedure) -> Procedure {
    use handoff_analyze::redact::scrub;
    for s in &mut p.steps {
        s.title = scrub(&s.title);
        s.description = scrub(&s.description);
    }
    p
}
