//! One procedure from many runs of a task (docs/plan-procedures.md, phase 1).
//!
//! Each run is already a sequence of steps. A step's signature keeps what is stable between runs
//! (the app, the window title with numbers and ids taken out, the controls clicked, shortcuts,
//! words) and drops what changes every time. Runs are aligned one after another against the
//! procedure built so far, maximising total similarity (a Needleman–Wunsch alignment in which
//! gaps cost nothing and only steps alike enough may pair). Each column becomes a procedure step:
//! core when every run has it, conditional otherwise, and conditional neighbours that split the
//! runs between them are alternatives. Nothing here uses the network or a model; the wording is
//! written afterwards from the matched steps.
//!
//! The person can correct the result ([`Fix`]): merge two steps, move one run's step to another
//! step or to a step of its own, or leave a run out as unusual. Corrections are kept as operations
//! and replayed after every alignment, so a new run never undoes them.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Two steps pair only from this similarity up.
const MATCH_FROM: f64 = 0.4;

/// One step of one run, with what the procedure compares and reports.
#[derive(Debug, Clone)]
pub struct RunStep {
    pub run_id: i64,
    pub step_id: i64,
    pub started_at: i64,
    pub ended_at: i64,
    pub app: String,
    pub window_title: String,
    pub title: String,
    pub description: String,
    /// Click targets as the accessibility API named them ("Approve invoice 1042").
    pub targets: Vec<String>,
    pub shortcuts: Vec<String>,
    pub notes: Vec<String>,
    pub frame_id: Option<i64>,
    /// The model's confidence in the step: below 0.5 when it could not tell why it is done.
    pub confidence: Option<f64>,
    /// The longest stretch in the step without input that was not a break (1 to 5 minutes),
    /// and the window it was spent on.
    pub wait_ms: i64,
}

/// A run: its id, when it started, and its steps in order.
#[derive(Debug, Clone)]
pub struct RunSteps {
    pub run_id: i64,
    pub started_at: i64,
    pub steps: Vec<RunStep>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Every run has it.
    Core,
    /// Some runs have it.
    Conditional,
    /// At this point runs do one of several things; the steps of a group share `group`.
    Alternative,
}

/// A step of the procedure.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcStep {
    pub kind: Kind,
    pub group: Option<usize>,
    pub app: String,
    pub title: String,
    pub description: String,
    /// When the step is done, for conditional steps and alternatives: from the person's notes,
    /// never guessed.
    pub condition: Option<String>,
    /// Runs that have the step, most recent first.
    pub runs: Vec<i64>,
    /// The run steps it was built from, matching `runs`.
    pub members: Vec<i64>,
    pub median_ms: i64,
    /// The screenshot to show: the most recent member's frame.
    pub frame: Option<(i64, i64)>,
    pub notes: Vec<String>,
    /// No member says why it is done: the model could not tell from the screen, nor a note.
    #[serde(default)]
    pub unclear: bool,
    /// The longest wait in any member, worth asking about.
    #[serde(default)]
    pub wait: Option<Wait>,
    /// What was clicked in the step, across its runs (the controls' names), for following it.
    #[serde(default)]
    pub targets: Vec<String>,
    /// The window it was done in, in the most recent run.
    #[serde(default)]
    pub window_title: String,
}

/// A wait in one run's step: what was on screen and for how long.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Wait {
    pub run_id: i64,
    pub step_id: i64,
    pub ms: i64,
    pub window: String,
}

/// A wait shorter than this is ordinary.
pub const WAIT_FROM_MS: i64 = 60_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Procedure {
    pub task_id: i64,
    pub built_at: i64,
    /// Runs it was built from, most recent first.
    pub runs: Vec<i64>,
    /// Runs the person left out as unusual.
    #[serde(default)]
    pub excluded: Vec<i64>,
    pub steps: Vec<ProcStep>,
    /// Whether the model wrote the wording (otherwise each step is named after its runs).
    pub written: bool,
}

/// A person's correction of the procedure, by run step ids, which stay the same between builds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Fix {
    /// The procedure steps holding run steps `a` and `b` are one step. Only when no run has both.
    Merge { a: i64, b: i64 },
    /// Run step `step` belongs with the procedure step holding `to`, or with `to: None` is a step
    /// of its own. Only into a step its run does not already have.
    Move { step: i64, to: Option<i64> },
    /// The run is unusual and does not shape the procedure.
    ExcludeRun { run: i64 },
}

// ---- signatures ---------------------------------------------------------------------------------

const STOP: &[&str] = &["the", "a", "an", "in", "on", "to", "of", "and", "for", "with", "at", "by", "it", "is"];

/// Lower-case words of `s`, without numbers, ids and filler words: what stays the same between
/// runs ("Invoice 1042 – Supplier Portal" and "Invoice 1043 – Supplier Portal" agree).
pub fn tokens(s: &str) -> HashSet<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|w| w.len() > 1 && !w.chars().any(|c| c.is_ascii_digit()) && !STOP.contains(&w.as_str()))
        .collect()
}

#[derive(Debug, Clone)]
struct Sig {
    app: String,
    title: HashSet<String>,
    acts: HashSet<String>,
    words: HashSet<String>,
}

fn sig(s: &RunStep) -> Sig {
    let mut acts: HashSet<String> = s.targets.iter().flat_map(|t| tokens(t)).collect();
    acts.extend(s.shortcuts.iter().map(|k| k.to_lowercase()));
    Sig {
        app: s.app.to_lowercase(),
        title: tokens(&s.window_title),
        acts,
        words: tokens(&format!("{} {}", s.title, s.description)),
    }
}

fn jaccard(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 0.0;
    }
    a.intersection(b).count() as f64 / a.union(b).count() as f64
}

/// How alike two steps are, 0 to 1. Different apps never match.
fn similarity(a: &Sig, b: &Sig) -> f64 {
    if a.app != b.app {
        return 0.0;
    }
    let (t, w) = (jaccard(&a.title, &b.title), jaccard(&a.words, &b.words));
    if a.acts.is_empty() && b.acts.is_empty() {
        0.7 * t + 0.3 * w
    } else {
        0.45 * t + 0.35 * jaccard(&a.acts, &b.acts) + 0.2 * w
    }
}

// ---- alignment ----------------------------------------------------------------------------------

/// A column of the alignment: (run index, step index) pairs.
type Column = Vec<(usize, usize)>;

fn column_similarity(col: &Column, sigs: &[Vec<Sig>], s: &Sig) -> f64 {
    col.iter().map(|&(r, i)| similarity(&sigs[r][i], s)).fold(0.0, f64::max)
}

/// Align `run` (index `r`) against `cols`, returning the new column order.
fn align_run(cols: Vec<Column>, sigs: &[Vec<Sig>], r: usize) -> Vec<Column> {
    let (n, m) = (cols.len(), sigs[r].len());
    let sim: Vec<Vec<f64>> = cols
        .iter()
        .map(|c| sigs[r].iter().map(|s| column_similarity(c, sigs, s)).collect())
        .collect();
    let mut score = vec![vec![0.0f64; m + 1]; n + 1];
    for i in 1..=n {
        for j in 1..=m {
            let mut best = score[i - 1][j].max(score[i][j - 1]);
            if sim[i - 1][j - 1] >= MATCH_FROM {
                best = best.max(score[i - 1][j - 1] + sim[i - 1][j - 1]);
            }
            score[i][j] = best;
        }
    }
    // Walk back, then emit columns in order: matched columns gain the run's step; the run's
    // unmatched steps become new columns where they fell; untouched columns stay.
    let mut ops = Vec::new(); // (Some(col), Some(step)) matched, (Some(col), None), (None, Some(step))
    let (mut i, mut j) = (n, m);
    while i > 0 || j > 0 {
        if i > 0 && j > 0 && sim[i - 1][j - 1] >= MATCH_FROM && (score[i][j] - (score[i - 1][j - 1] + sim[i - 1][j - 1])).abs() < 1e-9 {
            ops.push((Some(i - 1), Some(j - 1)));
            i -= 1;
            j -= 1;
        } else if i > 0 && (j == 0 || score[i][j] == score[i - 1][j]) {
            ops.push((Some(i - 1), None));
            i -= 1;
        } else {
            ops.push((None, Some(j - 1)));
            j -= 1;
        }
    }
    ops.reverse();
    let mut cols: Vec<Option<Column>> = cols.into_iter().map(Some).collect();
    ops.into_iter()
        .map(|op| match op {
            (Some(c), Some(s)) => {
                let mut col = cols[c].take().unwrap();
                col.push((r, s));
                col
            }
            (Some(c), None) => cols[c].take().unwrap(),
            (None, Some(s)) => vec![(r, s)],
            (None, None) => unreachable!(),
        })
        .collect()
}

fn median(mut v: Vec<i64>) -> i64 {
    if v.is_empty() {
        return 0;
    }
    v.sort_unstable();
    v[v.len() / 2]
}

/// Replay the person's corrections on the aligned columns, in the order they were made. A fix
/// whose steps are gone (a run deleted) or that no longer fits (a run has both steps) is skipped.
fn apply_fixes(cols: &mut Vec<Column>, runs: &[&RunSteps], fixes: &[Fix]) {
    let find = |cols: &Vec<Column>, id: i64| -> Option<(usize, usize)> {
        cols.iter().enumerate().find_map(|(c, col)| {
            col.iter().position(|&(r, i)| runs[r].steps[i].step_id == id).map(|k| (c, k))
        })
    };
    for fix in fixes {
        match *fix {
            Fix::Merge { a, b } => {
                let (Some((ca, _)), Some((cb, _))) = (find(cols, a), find(cols, b)) else { continue };
                if ca == cb || cols[cb].iter().any(|x| cols[ca].iter().any(|y| y.0 == x.0)) {
                    continue;
                }
                // Where the earlier of the two was.
                let gone = cols.remove(ca.max(cb));
                cols[ca.min(cb)].extend(gone);
            }
            Fix::Move { step, to } => {
                let Some((c, k)) = find(cols, step) else { continue };
                let run = cols[c][k].0;
                match to {
                    Some(to) => {
                        let Some((ct, _)) = find(cols, to) else { continue };
                        if ct == c || cols[ct].iter().any(|x| x.0 == run) {
                            continue;
                        }
                        let m = cols[c].remove(k);
                        cols[ct].push(m);
                        if cols[c].is_empty() {
                            cols.remove(c);
                        }
                    }
                    None if cols[c].len() > 1 => {
                        let m = cols[c].remove(k);
                        cols.insert(c + 1, vec![m]);
                    }
                    None => {}
                }
            }
            Fix::ExcludeRun { .. } => {}
        }
    }
}

/// Build the procedure's steps from runs (any order), with the person's corrections. Wording is
/// each step's most common title until the model writes it.
pub fn build(task_id: i64, runs: &[RunSteps], fixes: &[Fix], now: i64) -> Procedure {
    let excluded: Vec<i64> = runs
        .iter()
        .map(|r| r.run_id)
        .filter(|id| fixes.contains(&Fix::ExcludeRun { run: *id }))
        .collect();
    let mut runs: Vec<&RunSteps> = runs.iter().filter(|r| !r.steps.is_empty() && !excluded.contains(&r.run_id)).collect();
    // The most recent run first: it sets the order, being the current way of doing the task.
    runs.sort_by_key(|r| std::cmp::Reverse(r.started_at));
    let sigs: Vec<Vec<Sig>> = runs.iter().map(|r| r.steps.iter().map(sig).collect()).collect();
    let mut cols: Vec<Column> = Vec::new();
    for r in 0..runs.len() {
        cols = align_run(cols, &sigs, r);
    }
    apply_fixes(&mut cols, &runs, fixes);
    let all: HashSet<usize> = (0..runs.len()).collect();
    let mut steps: Vec<ProcStep> = cols
        .iter()
        .map(|col| {
            let mut col = col.clone();
            col.sort_by_key(|&(r, _)| r); // most recent run first
            let member = |&(r, i): &(usize, usize)| &runs[r].steps[i];
            let mut counts: HashMap<&str, usize> = HashMap::new();
            for m in &col {
                *counts.entry(member(m).title.as_str()).or_default() += 1;
            }
            let latest = member(&col[0]);
            // The most common title; on a tie, the latest run's.
            let best = counts.values().copied().max().unwrap_or(0);
            let title = if counts.get(latest.title.as_str()) == Some(&best) {
                latest.title.clone()
            } else {
                counts.iter().filter(|(_, c)| **c == best).map(|(t, _)| *t).min().unwrap_or_default().to_string()
            };
            let mut notes: Vec<String> = Vec::new();
            for m in &col {
                for n in &member(m).notes {
                    if !notes.contains(n) {
                        notes.push(n.clone());
                    }
                }
            }
            let runs_here: HashSet<usize> = col.iter().map(|&(r, _)| r).collect();
            let core = runs_here == all;
            let rated: Vec<f64> = col.iter().filter_map(|m| member(m).confidence).collect();
            let unclear = notes.is_empty() && !rated.is_empty() && rated.iter().all(|c| *c < 0.5);
            let wait = col
                .iter()
                .map(member)
                .filter(|m| m.wait_ms >= WAIT_FROM_MS)
                .max_by_key(|m| m.wait_ms)
                .map(|m| Wait {
                    run_id: m.run_id,
                    step_id: m.step_id,
                    ms: m.wait_ms,
                    window: if m.window_title.is_empty() { m.app.clone() } else { m.window_title.clone() },
                });
            ProcStep {
                kind: if core { Kind::Core } else { Kind::Conditional },
                group: None,
                app: latest.app.clone(),
                title,
                description: latest.description.clone(),
                // A note on a step only some runs have says when it is done (it is what the
                // question about it asks); the model may only reword it from the notes.
                condition: (!core).then(|| notes.first().cloned()).flatten(),
                runs: col.iter().map(|&(r, _)| runs[r].run_id).collect(),
                members: col.iter().map(|m| member(m).step_id).collect(),
                median_ms: median(col.iter().map(|m| member(m).ended_at - member(m).started_at).collect()),
                frame: latest.frame_id.map(|f| (latest.run_id, f)),
                notes,
                unclear,
                wait,
                targets: {
                    let mut t: Vec<String> = Vec::new();
                    for m in &col {
                        for l in &member(m).targets {
                            let l = l.trim();
                            if !l.is_empty() && !t.iter().any(|x| x == l) && t.len() < 8 {
                                t.push(l.to_string());
                            }
                        }
                    }
                    t
                },
                window_title: latest.window_title.clone(),
            }
        })
        .collect();
    group_alternatives(&mut steps, runs.len());
    Procedure {
        task_id,
        built_at: now,
        runs: runs.iter().map(|r| r.run_id).collect(),
        excluded,
        steps,
        written: false,
    }
}

/// Between two core steps, conditional steps whose runs do not overlap and that together cover
/// every run are alternatives: at that point each run did one of them. They are put together,
/// the most common first, where the most common one was.
fn group_alternatives(steps: &mut Vec<ProcStep>, n_runs: usize) {
    let mut out: Vec<ProcStep> = Vec::with_capacity(steps.len());
    let mut group = 0;
    let mut segment: Vec<ProcStep> = Vec::new();
    let flush = |segment: &mut Vec<ProcStep>, out: &mut Vec<ProcStep>, group: &mut usize| {
        let mut picked: Vec<Vec<usize>> = Vec::new(); // groups, as indices into segment
        let mut used: HashSet<usize> = HashSet::new();
        loop {
            let mut order: Vec<usize> = (0..segment.len()).filter(|i| !used.contains(i)).collect();
            order.sort_by_key(|&i| std::cmp::Reverse(segment[i].runs.len()));
            let mut members: Vec<usize> = Vec::new();
            let mut covered: HashSet<i64> = HashSet::new();
            for i in order {
                if segment[i].runs.iter().all(|r| !covered.contains(r)) {
                    covered.extend(segment[i].runs.iter().copied());
                    members.push(i);
                }
            }
            if members.len() >= 2 && covered.len() == n_runs {
                used.extend(members.iter().copied());
                picked.push(members);
            } else {
                break;
            }
        }
        let anchor: HashMap<usize, usize> = picked.iter().enumerate().map(|(g, m)| (m[0], g)).collect();
        let in_group: HashSet<usize> = picked.iter().flatten().copied().collect();
        let mut taken: Vec<Option<ProcStep>> = segment.drain(..).map(Some).collect();
        for i in 0..taken.len() {
            if let Some(&g) = anchor.get(&i) {
                for &m in &picked[g] {
                    let mut s = taken[m].take().unwrap();
                    s.kind = Kind::Alternative;
                    s.group = Some(*group);
                    out.push(s);
                }
                *group += 1;
            } else if !in_group.contains(&i) {
                out.push(taken[i].take().unwrap());
            }
        }
    };
    for s in steps.drain(..) {
        if s.kind == Kind::Core {
            flush(&mut segment, &mut out, &mut group);
            out.push(s);
        } else {
            segment.push(s);
        }
    }
    flush(&mut segment, &mut out, &mut group);
    *steps = out;
}

// ---- versions ---------------------------------------------------------------------------------

/// How a procedure step changed between two versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Added,
    Removed,
    NowSometimes,
    NowAlways,
    NowOneOfSeveral,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Change {
    pub kind: ChangeKind,
    /// The step's title in the newer version (the older one's for a removed step).
    pub title: String,
    /// "in 1 of 4 recordings" for steps that are not in every run.
    pub how_often: Option<String>,
}

/// What changed from `old` to `new`. Steps are the same when they share a run step (the same
/// recording's step went into both), or failing that, when their titles are the same.
pub fn changes(old: &Procedure, new: &Procedure) -> Vec<Change> {
    let same = |a: &ProcStep, b: &ProcStep| {
        a.members.iter().any(|m| b.members.contains(m)) || a.title.eq_ignore_ascii_case(&b.title)
    };
    let often = |s: &ProcStep, of: usize| (s.kind != Kind::Core).then(|| format!("in {} of {of} recordings", s.runs.len()));
    let mut out = Vec::new();
    for n in &new.steps {
        match old.steps.iter().find(|o| same(o, n)) {
            None => out.push(Change { kind: ChangeKind::Added, title: n.title.clone(), how_often: often(n, new.runs.len()) }),
            Some(o) if o.kind != n.kind => {
                let kind = match n.kind {
                    Kind::Core => ChangeKind::NowAlways,
                    Kind::Conditional => ChangeKind::NowSometimes,
                    Kind::Alternative => ChangeKind::NowOneOfSeveral,
                };
                out.push(Change { kind, title: n.title.clone(), how_often: often(n, new.runs.len()) });
            }
            Some(_) => {}
        }
    }
    for o in &old.steps {
        if !new.steps.iter().any(|n| same(o, n)) {
            out.push(Change { kind: ChangeKind::Removed, title: o.title.clone(), how_often: None });
        }
    }
    out
}

// ---- questions ----------------------------------------------------------------------------------

/// A question about the procedure, asked after recording; the answer becomes a note on `step_id`
/// (the run step it is about), which the next build uses for the condition.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Question {
    /// Stable between builds, so a skipped question stays skipped.
    pub key: String,
    pub text: String,
    pub run_id: i64,
    pub step_id: i64,
}

/// Questions about what nobody has explained yet, most valuable first, at most `max`: how the
/// latest recording differs (a step every other run has is missing, or a step is new), then
/// alternatives, steps only some runs have, long waits, and steps whose purpose the screen does
/// not show.
pub fn questions(p: &Procedure, run_dates: &HashMap<i64, String>, max: usize) -> Vec<Question> {
    let n = p.runs.len();
    let latest = p.runs.first().copied();
    let latest_date = latest.and_then(|r| run_dates.get(&r).cloned()).unwrap_or_else(|| "your latest recording".into());
    let mut out = Vec::new();
    let mut done_groups = HashSet::new();
    for s in &p.steps {
        let explained = s.condition.is_some() || !s.notes.is_empty();
        if !explained {
            let only_latest = n >= 2 && latest.is_some_and(|l| s.runs == [l]);
            // An alternative the latest run did differently is asked about as an alternative.
            let all_but_latest = n >= 3
                && s.kind == Kind::Conditional
                && s.runs.len() == n - 1
                && latest.is_some_and(|l| !s.runs.contains(&l));
            if all_but_latest {
                out.push(Question {
                    key: format!("skip:{}", s.title.to_lowercase()),
                    text: format!(
                        "In your latest recording ({latest_date}) you did not \"{}\", which every other recording has. Was that on purpose? When is it left out?",
                        s.title
                    ),
                    run_id: s.runs[0],
                    step_id: s.members[0],
                });
                continue;
            }
            if only_latest && s.kind == Kind::Conditional {
                out.push(Question {
                    key: format!("new:{}", s.title.to_lowercase()),
                    text: format!(
                        "Your latest recording ({latest_date}) has a step the others do not: \"{}\". Is it part of the task now, and when is it done?",
                        s.title
                    ),
                    run_id: s.runs[0],
                    step_id: s.members[0],
                });
                continue;
            }
            match s.kind {
                Kind::Core => {}
                Kind::Conditional => out.push(Question {
                    key: format!("when:{}", s.title.to_lowercase()),
                    text: format!(
                        "In {} of {n} runs you did \"{}\". When do you do it, and when not?",
                        s.runs.len(),
                        s.title
                    ),
                    run_id: s.runs[0],
                    step_id: s.members[0],
                }),
                Kind::Alternative => {
                    let g = s.group.unwrap_or(0);
                    if done_groups.insert(g) {
                        let group: Vec<&ProcStep> = p.steps.iter().filter(|o| o.group == Some(g)).collect();
                        let usual = group.iter().max_by_key(|o| o.runs.len()).unwrap();
                        for other in group.iter().filter(|o| !std::ptr::eq(**o, *usual)) {
                            let date = run_dates.get(&other.runs[0]).cloned().unwrap_or_else(|| "one run".into());
                            out.push(Question {
                                key: format!("why:{}|{}", usual.title.to_lowercase(), other.title.to_lowercase()),
                                text: format!(
                                    "Usually you \"{}\"; on {date} you \"{}\" instead. Why, and when does that happen?",
                                    usual.title, other.title
                                ),
                                run_id: other.runs[0],
                                step_id: other.members[0],
                            });
                        }
                    }
                }
            }
        }
        // Waits and unclear purposes are asked about even on explained steps' siblings, but not
        // when a note already covers the step.
        if !s.notes.is_empty() {
            continue;
        }
        if let Some(w) = &s.wait {
            out.push(Question {
                key: format!("wait:{}", s.title.to_lowercase()),
                text: format!(
                    "During \"{}\" you waited about {} on \"{}\". What were you waiting for or checking?",
                    s.title,
                    crate::duration::humanize_ms(w.ms),
                    w.window
                ),
                run_id: w.run_id,
                step_id: w.step_id,
            });
        } else if s.unclear {
            out.push(Question {
                key: format!("purpose:{}", s.title.to_lowercase()),
                text: format!("Why is \"{}\" done? Nothing on the screen says.", s.title),
                run_id: s.runs[0],
                step_id: s.members[0],
            });
        }
    }
    let rank = |q: &Question| match q.key.split(':').next().unwrap_or("") {
        "skip" | "new" => 0,
        "why" => 1,
        "when" => 2,
        "wait" => 3,
        _ => 4,
    };
    out.sort_by_key(rank);
    out.truncate(max);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(run: i64, id: i64, at: i64, app: &str, window: &str, title: &str, targets: &[&str]) -> RunStep {
        RunStep {
            run_id: run,
            step_id: id,
            started_at: at,
            ended_at: at + 60_000,
            app: app.into(),
            window_title: window.into(),
            title: title.into(),
            description: String::new(),
            targets: targets.iter().map(|t| t.to_string()).collect(),
            shortcuts: Vec::new(),
            notes: Vec::new(),
            frame_id: Some(id * 10),
            confidence: Some(0.7),
            wait_ms: 0,
        }
    }

    fn portal(run: i64, base: i64, invoice: u32, extra: Option<RunStep>, remittance_by_email: bool) -> RunSteps {
        let t = run * 1_000_000;
        let mut steps = vec![step(run, base, t, "Safari", &format!("Invoice {invoice} – Supplier Portal"), "Open the invoices", &[])];
        steps.push(step(run, base + 1, t + 1, "Safari", &format!("Invoice {invoice} – Supplier Portal"), &format!("Approve invoice {invoice}"), &[&format!("Approve invoice {invoice}")]));
        if let Some(e) = extra {
            steps.push(e);
        }
        if remittance_by_email {
            steps.push(step(run, base + 3, t + 3, "Mail", "Remittance advice – Inbox", "Save the remittance from the email", &["Save attachment"]));
        } else {
            steps.push(step(run, base + 3, t + 3, "Safari", "Remittances – Supplier Portal", "Download remittance", &["Download remittance"]));
        }
        steps.push(step(run, base + 4, t + 4, "TextEdit", "remittance-log.txt", "Record it in the ledger", &[]));
        RunSteps { run_id: run, started_at: t, steps }
    }

    #[test]
    fn signatures_ignore_what_changes_between_runs() {
        assert_eq!(tokens("Invoice 1042 – Supplier Portal"), tokens("Invoice 1043 – Supplier Portal"));
        assert!(tokens("PO-7731 paid on 30.10").contains("paid"));
        assert!(!tokens("PO-7731").contains("po-7731"));
    }

    #[test]
    fn runs_align_into_core_conditional_and_alternative_steps() {
        let second = |run: i64| step(run, run * 100 + 2, run * 1_000_000 + 2, "Mail", "Second approval – Finance", "Ask Finance for a second approval", &["Send"]);
        let runs = vec![
            portal(1, 100, 1040, None, false),
            portal(2, 200, 1041, Some(second(2)), false),
            portal(3, 300, 1042, None, true),
            portal(4, 400, 1043, Some(second(4)), false),
        ];
        let p = build(7, &runs, &[], 0);
        assert_eq!(p.runs, [4, 3, 2, 1], "most recent first");
        let summary: Vec<(Kind, &str, usize)> = p.steps.iter().map(|s| (s.kind, s.title.as_str(), s.runs.len())).collect();
        assert_eq!(
            summary,
            [
                (Kind::Core, "Open the invoices", 4),
                (Kind::Core, "Approve invoice 1043", 4),
                (Kind::Conditional, "Ask Finance for a second approval", 2),
                (Kind::Alternative, "Download remittance", 3),
                (Kind::Alternative, "Save the remittance from the email", 1),
                (Kind::Core, "Record it in the ledger", 4),
            ]
        );
        assert_eq!(p.steps[3].group, p.steps[4].group);
        assert_eq!(p.steps[0].median_ms, 60_000);
        assert_eq!(p.steps[0].frame, Some((4, 4000)), "the most recent run's screenshot");
    }

    #[test]
    fn questions_ask_about_alternatives_first_then_conditions() {
        let runs = vec![
            portal(1, 100, 1040, None, false),
            portal(2, 200, 1041, Some(step(2, 202, 2_000_002, "Mail", "Second approval – Finance", "Ask Finance for a second approval", &["Send"])), false),
            portal(3, 300, 1042, None, true),
        ];
        let p = build(7, &runs, &[], 0);
        let dates = HashMap::from([(3, "14 May".to_string())]);
        let q = questions(&p, &dates, 5);
        assert_eq!(q.len(), 2);
        assert!(q[0].text.starts_with("Usually you \"Download remittance\"; on 14 May you \"Save the remittance"));
        assert_eq!((q[0].run_id, q[0].step_id), (3, 303));
        assert!(q[1].text.starts_with("In 1 of 3 runs you did \"Ask Finance for a second approval\""));
        // Once a note explains it, the question is not asked.
        let mut p = p;
        for s in &mut p.steps {
            s.notes = vec!["When the invoice is over £500".into()];
        }
        assert!(questions(&p, &dates, 5).is_empty());
    }

    #[test]
    fn a_single_run_is_all_core_and_asks_nothing() {
        let p = build(1, &[portal(1, 100, 1040, None, false)], &[], 0);
        assert!(p.steps.iter().all(|s| s.kind == Kind::Core && s.condition.is_none()));
        assert!(questions(&p, &HashMap::new(), 5).is_empty());
    }

    #[test]
    fn a_note_on_a_sometimes_step_is_its_condition() {
        let mut second = step(2, 202, 2_000_002, "Mail", "Second approval – Finance", "Ask Finance for a second approval", &["Send"]);
        second.notes = vec!["Only when the invoice is over £500".into()];
        let p = build(7, &[portal(1, 100, 1040, None, false), portal(2, 200, 1041, Some(second), false)], &[], 0);
        let s = p.steps.iter().find(|s| s.kind == Kind::Conditional).unwrap();
        assert_eq!(s.condition.as_deref(), Some("Only when the invoice is over £500"));
        assert!(questions(&p, &HashMap::new(), 5).is_empty(), "answered: not asked again");
    }

    fn titles(p: &Procedure) -> Vec<(Kind, &str, usize)> {
        p.steps.iter().map(|s| (s.kind, s.title.as_str(), s.runs.len())).collect()
    }

    #[test]
    fn merging_two_steps_makes_them_one() {
        let runs = vec![portal(1, 100, 1040, None, false), portal(2, 200, 1041, None, true)];
        // Download (run 1, step 103) and save from email (run 2, step 203) are one step to the person.
        let p = build(7, &runs, &[Fix::Merge { a: 203, b: 103 }], 0);
        assert!(p.steps.iter().all(|s| s.kind == Kind::Core), "{:?}", titles(&p));
        assert_eq!(p.steps.len(), 4);
        let merged = &p.steps[2];
        assert_eq!(merged.members.len(), 2);
        assert_eq!(merged.runs, [2, 1], "most recent run first");
    }

    #[test]
    fn a_merge_that_would_put_two_steps_of_one_run_together_is_skipped() {
        let runs = vec![portal(1, 100, 1040, None, false), portal(2, 200, 1041, None, false)];
        let plain = build(7, &runs, &[], 0);
        let p = build(7, &runs, &[Fix::Merge { a: 101, b: 203 }], 0);
        assert_eq!(titles(&p), titles(&plain));
    }

    #[test]
    fn moving_a_step_out_or_into_another_step() {
        let runs = vec![portal(1, 100, 1040, None, false), portal(2, 200, 1041, None, false)];
        // Run 1's approval is not the same as run 2's: it becomes a step of its own, right after.
        let p = build(7, &runs, &[Fix::Move { step: 101, to: None }], 0);
        assert_eq!(
            titles(&p).iter().map(|t| (t.0, t.2)).collect::<Vec<_>>(),
            [(Kind::Core, 2), (Kind::Alternative, 1), (Kind::Alternative, 1), (Kind::Core, 2), (Kind::Core, 2)]
        );
        // And moved back where it was.
        let p = build(7, &runs, &[Fix::Move { step: 101, to: None }, Fix::Move { step: 101, to: Some(201) }], 0);
        assert_eq!(p.steps.len(), 4);
        assert!(p.steps.iter().all(|s| s.kind == Kind::Core));
    }

    #[test]
    fn an_unusual_run_does_not_shape_the_procedure() {
        let runs = vec![
            portal(1, 100, 1040, None, false),
            portal(2, 200, 1041, None, false),
            portal(3, 300, 1042, None, true),
        ];
        let p = build(7, &runs, &[Fix::ExcludeRun { run: 3 }], 0);
        assert_eq!(p.runs, [2, 1]);
        assert_eq!(p.excluded, [3]);
        assert!(p.steps.iter().all(|s| s.kind == Kind::Core), "the email step was only in run 3");
    }

    #[test]
    fn corrections_survive_a_new_run_and_ignore_steps_that_are_gone() {
        let mut runs = vec![portal(1, 100, 1040, None, false), portal(2, 200, 1041, None, true)];
        let fixes = [Fix::Merge { a: 203, b: 103 }, Fix::Move { step: 999, to: None }, Fix::ExcludeRun { run: 42 }];
        runs.push(portal(3, 300, 1042, None, true));
        let p = build(7, &runs, &fixes, 0);
        assert!(p.excluded.is_empty());
        let merged = p.steps.iter().find(|s| s.members.contains(&103)).unwrap();
        assert!(merged.members.contains(&203) && merged.members.contains(&303), "{:?}", titles(&p));
        assert_eq!(merged.kind, Kind::Core);
    }

    #[test]
    fn the_latest_recording_is_compared_with_the_others() {
        // Runs 1 to 3 have the second approval; the latest, 4, does not, and adds a new step.
        let second = |run: i64| step(run, run * 100 + 2, run * 1_000_000 + 2, "Mail", "Second approval – Finance", "Ask Finance for a second approval", &["Send"]);
        let mut latest = portal(4, 400, 1043, None, false);
        latest.steps.insert(1, step(4, 499, 4_000_000 + 1, "Excel", "Budget.xlsx", "Check the budget sheet", &[]));
        let runs = vec![
            portal(1, 100, 1040, Some(second(1)), false),
            portal(2, 200, 1041, Some(second(2)), false),
            portal(3, 300, 1042, Some(second(3)), false),
            latest,
        ];
        let p = build(7, &runs, &[], 0);
        let dates = HashMap::from([(4, "30 Oct".to_string())]);
        let q = questions(&p, &dates, 5);
        assert!(q[0].key.starts_with("skip:") || q[0].key.starts_with("new:"), "{q:?}");
        let skip = q.iter().find(|x| x.key.starts_with("skip:")).expect("skipped step asked about");
        assert!(skip.text.starts_with("In your latest recording (30 Oct) you did not \"Ask Finance for a second approval\""));
        assert_eq!(skip.run_id, 3, "the answer goes on a run that has the step");
        let new = q.iter().find(|x| x.key.starts_with("new:")).expect("new step asked about");
        assert!(new.text.contains("\"Check the budget sheet\""));
        assert_eq!((new.run_id, new.step_id), (4, 499));
        assert!(!q.iter().any(|x| x.key.starts_with("when:")), "not asked twice: {q:?}");
    }

    #[test]
    fn long_waits_and_unclear_steps_are_asked_about() {
        let mut a = portal(1, 100, 1040, None, false);
        let mut b = portal(2, 200, 1041, None, false);
        a.steps[1].wait_ms = 3 * 60_000;
        for r in [&mut a, &mut b] {
            r.steps[3].confidence = Some(0.4);
        }
        let p = build(7, &[a, b], &[], 0);
        let q = questions(&p, &HashMap::new(), 5);
        let keys: Vec<&str> = q.iter().map(|x| x.key.split(':').next().unwrap()).collect();
        assert_eq!(keys, ["wait", "purpose"], "{q:?}");
        assert!(q[0].text.starts_with("During \"Approve invoice 1041\" you waited about 3 min on \"Invoice 1040 – Supplier Portal\""), "{}", q[0].text);
        assert_eq!((q[0].run_id, q[0].step_id), (1, 101));
        assert_eq!(q[1].text, "Why is \"Record it in the ledger\" done? Nothing on the screen says.");
    }

    #[test]
    fn versions_say_what_changed() {
        let second = |run: i64| step(run, run * 100 + 2, run * 1_000_000 + 2, "Mail", "Second approval – Finance", "Ask Finance for a second approval", &["Send"]);
        let old = build(7, &[portal(1, 100, 1040, None, false), portal(2, 200, 1041, None, false)], &[], 0);
        // Since then: one run with a second approval, one by email.
        let new = build(
            7,
            &[
                portal(1, 100, 1040, None, false),
                portal(2, 200, 1041, None, false),
                portal(3, 300, 1042, Some(second(3)), false),
                portal(4, 400, 1043, None, true),
            ],
            &[],
            0,
        );
        let c = changes(&old, &new);
        assert!(c.contains(&Change { kind: ChangeKind::Added, title: "Ask Finance for a second approval".into(), how_often: Some("in 1 of 4 recordings".into()) }), "{c:?}");
        assert!(c.iter().any(|x| x.kind == ChangeKind::NowOneOfSeveral && x.title == "Download remittance"), "{c:?}");
        assert!(c.iter().any(|x| x.kind == ChangeKind::Added && x.title == "Save the remittance from the email"), "{c:?}");
        assert!(!c.iter().any(|x| x.kind == ChangeKind::Removed), "{c:?}");
        assert!(changes(&new, &new).is_empty());
    }
}
