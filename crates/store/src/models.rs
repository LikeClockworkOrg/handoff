use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub id: i64,
    pub name: String,
    pub created_at: i64,
    pub notes: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunStatus {
    Recording,
    Review,
    Final,
}

impl RunStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            RunStatus::Recording => "recording",
            RunStatus::Review => "review",
            RunStatus::Final => "final",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "recording" => Some(RunStatus::Recording),
            "review" => Some(RunStatus::Review),
            "final" => Some(RunStatus::Final),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Run {
    pub id: i64,
    pub task_id: i64,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub paused_ms: i64,
    pub status: RunStatus,
    pub notes: String,
    /// Model-written overview of the task, set by analysis.
    pub summary: Option<String>,
    pub prerequisites: Vec<String>,
}

impl Run {
    /// Wall-clock time minus pauses, in milliseconds. `None` while the run is still open.
    pub fn active_ms(&self) -> Option<i64> {
        self.ended_at
            .map(|end| (end - self.started_at - self.paused_ms).max(0))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pause {
    pub id: i64,
    pub run_id: i64,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FrameTrigger {
    Click,
    Window,
    Heartbeat,
    /// One of the quick frames taken during a drag, for a short clip of it.
    Clip,
}

impl FrameTrigger {
    pub fn as_str(self) -> &'static str {
        match self {
            FrameTrigger::Click => "click",
            FrameTrigger::Window => "window",
            FrameTrigger::Heartbeat => "heartbeat",
            FrameTrigger::Clip => "clip",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "click" => Some(FrameTrigger::Click),
            "window" => Some(FrameTrigger::Window),
            "heartbeat" => Some(FrameTrigger::Heartbeat),
            "clip" => Some(FrameTrigger::Clip),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewFrame {
    pub run_id: i64,
    pub ts: i64,
    /// Path relative to the run folder, e.g. `0007.webp`.
    pub path: String,
    pub phash: String,
    pub app: String,
    pub window_title: String,
    pub w: u32,
    pub h: u32,
    pub trigger: FrameTrigger,
    /// Monitor rectangle the frame came from, in the OS's global coordinates.
    pub mon_x: i32,
    pub mon_y: i32,
    pub mon_w: u32,
    pub mon_h: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Frame {
    pub id: i64,
    pub run_id: i64,
    pub ts: i64,
    pub path: String,
    pub phash: String,
    pub app: String,
    pub window_title: String,
    pub w: u32,
    pub h: u32,
    pub trigger: FrameTrigger,
    pub ocr_text: Option<String>,
    pub redacted: bool,
    pub deleted: bool,
    pub mon_x: i32,
    pub mon_y: i32,
    pub mon_w: u32,
    pub mon_h: u32,
}

impl Frame {
    /// Map a point in the OS's global coordinate space onto this frame's pixels.
    pub fn to_image_point(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        if self.mon_w == 0 || self.mon_h == 0 {
            return None;
        }
        let fx = (x - self.mon_x) as f64 / self.mon_w as f64 * self.w as f64;
        let fy = (y - self.mon_y) as f64 / self.mon_h as f64 * self.h as f64;
        if fx < 0.0 || fy < 0.0 || fx > self.w as f64 || fy > self.h as f64 {
            return None;
        }
        Some((fx.round() as i32, fy.round() as i32))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewEvent {
    pub run_id: i64,
    pub ts: i64,
    /// `click`, `shortcut`, `keycount`, `typed`, `window_change`, `idle`.
    pub kind: String,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub button: Option<String>,
    pub keys: Option<String>,
    pub app: String,
    pub window_title: String,
    pub payload: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub id: i64,
    pub run_id: i64,
    pub ts: i64,
    pub kind: String,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub button: Option<String>,
    pub keys: Option<String>,
    pub app: String,
    pub window_title: String,
    pub payload: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExclusionKind {
    App,
    TitleRegex,
}

impl ExclusionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ExclusionKind::App => "app",
            ExclusionKind::TitleRegex => "title_regex",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "app" => Some(ExclusionKind::App),
            "title_regex" => Some(ExclusionKind::TitleRegex),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExclusionMode {
    Pause,
    Blur,
}

impl ExclusionMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ExclusionMode::Pause => "pause",
            ExclusionMode::Blur => "blur",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "pause" => Some(ExclusionMode::Pause),
            "blur" => Some(ExclusionMode::Blur),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrandRow {
    pub id: i64,
    pub name: String,
    /// The export crate's `Brand`, as JSON.
    pub settings: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Exclusion {
    pub id: i64,
    /// `global` or `task:<id>`.
    pub scope: String,
    pub kind: ExclusionKind,
    pub pattern: String,
    pub mode: ExclusionMode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewStep {
    pub idx: i64,
    pub started_at: i64,
    pub ended_at: i64,
    pub app: String,
    pub title: String,
    pub description: String,
    pub frame_id: Option<i64>,
    pub confidence: Option<f64>,
    /// Looks unrelated to the task (a detour); left out of the guide unless kept.
    #[serde(default)]
    pub detour: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Step {
    pub id: i64,
    pub run_id: i64,
    pub idx: i64,
    pub started_at: i64,
    pub ended_at: i64,
    pub app: String,
    pub title: String,
    pub description: String,
    pub frame_id: Option<i64>,
    pub confidence: Option<f64>,
    pub user_edited: bool,
    pub detour: bool,
    /// The person's choice: `Some(true)` in the guide, `Some(false)` left out, `None` follows
    /// `detour`.
    pub keep: Option<bool>,
    /// What the person drew on the step's screenshot, if anything.
    pub markup: Option<Markup>,
}

/// A crop and drawn shapes on a step's screenshot, in the frame's pixel coordinates.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Markup {
    pub crop: Option<Area>,
    #[serde(default)]
    pub shapes: Vec<Shape>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Area {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// A box (corners `x1,y1` and `x2,y2`) or an arrow (from `x1,y1`, pointing at `x2,y2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shape {
    pub kind: ShapeKind,
    pub x1: i32,
    pub y1: i32,
    pub x2: i32,
    pub y2: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKind {
    Box,
    Arrow,
}

impl Step {
    /// Whether the step goes into the guide, the export and the summary.
    pub fn included(&self) -> bool {
        self.keep.unwrap_or(!self.detour)
    }
}

/// Context added by the person: typed or a transcribed voice note, about one moment or a span
/// of the recording.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Note {
    pub id: i64,
    pub run_id: i64,
    pub created_at: i64,
    pub start_ts: i64,
    pub end_ts: i64,
    pub text: String,
    /// `typed` or `voice`.
    pub source: String,
}

/// An area of a screenshot blurred in exports because its text holds a personal detail, in image
/// pixels. `active` is false once the person chose to show it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FrameMask {
    pub id: i64,
    pub frame_id: i64,
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    /// What was found there, in words: "email address".
    pub what: String,
    pub active: bool,
}

impl Note {
    /// Whether the note is about the time span `start..=end`. A note made at a moment counts when
    /// the moment is inside it, ends included; a note about a span (steps chosen afterwards, an
    /// answer about a step) must overlap it by more than a shared boundary, or it would also land
    /// on the steps just before and after.
    pub fn covers(&self, start: i64, end: i64) -> bool {
        if self.start_ts == self.end_ts {
            self.start_ts >= start && self.start_ts <= end
        } else {
            self.start_ts < end && self.end_ts > start
        }
    }
}

/// An application seen during a run: its kept frames and its clicks, shortcuts and typing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUsage {
    pub app: String,
    pub frames: i64,
    pub events: i64,
}

/// A window title captured during a run. Titles reach the guide and the playbook, so Review
/// lists them for checking.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TitleUsage {
    pub title: String,
    pub app: String,
    /// Frames and events carrying the title.
    pub count: i64,
}

#[cfg(test)]
mod note_tests {
    use super::Note;

    fn note(start_ts: i64, end_ts: i64) -> Note {
        Note { id: 1, run_id: 1, created_at: 0, start_ts, end_ts, text: "why".into(), source: "typed".into() }
    }

    #[test]
    fn a_note_about_a_step_does_not_spill_onto_its_neighbours() {
        // Steps 0..100, 100..200, 200..300; a note about the middle one.
        let n = note(100, 200);
        assert!(!n.covers(0, 100) && n.covers(100, 200) && !n.covers(200, 300));
        // A moment, as typed while recording: the step it falls in, ends included.
        assert!(note(150, 150).covers(100, 200));
        assert!(note(200, 200).covers(100, 200));
        assert!(!note(250, 250).covers(100, 200));
        // A note over two steps covers both.
        let both = note(0, 200);
        assert!(both.covers(0, 100) && both.covers(100, 200) && !both.covers(200, 300));
    }
}

/// Something a search found: a task's name, a step, a note or text read off a screenshot.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SearchHit {
    pub task_id: i64,
    pub task_name: String,
    /// The run it is in; none for a task's name.
    pub run_id: Option<i64>,
    pub run_started_at: Option<i64>,
    /// "task", "step", "note" or "screen".
    pub kind: &'static str,
    /// The step's position in its run, for a step.
    pub step_idx: Option<i64>,
    /// The text that matched: a step's title and description, a note, a screenshot's text.
    pub text: String,
}
