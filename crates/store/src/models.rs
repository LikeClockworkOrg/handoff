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
}

impl FrameTrigger {
    pub fn as_str(self) -> &'static str {
        match self {
            FrameTrigger::Click => "click",
            FrameTrigger::Window => "window",
            FrameTrigger::Heartbeat => "heartbeat",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "click" => Some(FrameTrigger::Click),
            "window" => Some(FrameTrigger::Window),
            "heartbeat" => Some(FrameTrigger::Heartbeat),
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
}

/// An application seen during a run and how many kept frames it has.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUsage {
    pub app: String,
    pub frames: i64,
}
