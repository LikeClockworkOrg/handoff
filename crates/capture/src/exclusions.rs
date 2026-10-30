//! The deny-list that pauses capture while an excluded app or window is in front.

use handoff_store::{Exclusion, ExclusionKind, ExclusionMode};
use regex::{Regex, RegexBuilder};

#[derive(Debug, Clone)]
pub struct Rule {
    pub kind: ExclusionKind,
    pub pattern: String,
    pub mode: ExclusionMode,
    regex: Option<Regex>,
}

impl Rule {
    pub fn new(kind: ExclusionKind, pattern: &str, mode: ExclusionMode) -> Self {
        let pattern = pattern.trim().to_string();
        let regex = match kind {
            ExclusionKind::TitleRegex => RegexBuilder::new(&pattern)
                .case_insensitive(true)
                .build()
                .ok(),
            ExclusionKind::App => None,
        };
        Rule {
            kind,
            pattern,
            mode,
            regex,
        }
    }

    /// Short label for the UI, e.g. `Mail` or `title ~ payslip`.
    pub fn label(&self) -> String {
        match self.kind {
            ExclusionKind::App => self.pattern.clone(),
            ExclusionKind::TitleRegex => format!("title ~ {}", self.pattern),
        }
    }

    fn matches(&self, app: &str, title: &str) -> bool {
        match self.kind {
            ExclusionKind::App => app_matches(&self.pattern, app),
            ExclusionKind::TitleRegex => match &self.regex {
                Some(re) => re.is_match(title),
                // Invalid regex: fall back to a case-insensitive substring match.
                None => title.to_lowercase().contains(&self.pattern.to_lowercase()),
            },
        }
    }
}

/// Normalise an application identifier for comparison: lowercase, without `.exe` / `.app`.
fn normalise_app(s: &str) -> String {
    let s = s.trim().to_lowercase();
    s.strip_suffix(".exe")
        .or_else(|| s.strip_suffix(".app"))
        .unwrap_or(&s)
        .to_string()
}

fn app_matches(pattern: &str, app: &str) -> bool {
    let (p, a) = (normalise_app(pattern), normalise_app(app));
    !p.is_empty() && (a == p || a.starts_with(&format!("{p} ")) || a.contains(&p))
}

/// Apps never captured, whatever the rules say: Handoff itself (pressing Record and Stop is not
/// part of anyone's task) and the system's permission, password and lock-screen prompts, which
/// are not part of the task and can show account details. Unlike an exclusion they do not pause
/// the clock; a prompt answered mid-task still took that time.
const IGNORED_APPS: &[&str] = &[
    "Handoff",
    // macOS
    "UserNotificationCenter",
    "SecurityAgent",
    "CoreServicesUIAgent",
    "universalAccessAuthWarn",
    "coreautha",
    "loginwindow",
    "ScreenSaverEngine",
    // Windows
    "consent.exe",
    "CredentialUIBroker.exe",
    "LogonUI.exe",
];

/// Whether `app` is one of [`IGNORED_APPS`]. Exact match after normalising, so an app that
/// merely contains one of the names is still recorded.
pub fn is_ignored_app(app: &str) -> bool {
    let a = normalise_app(app);
    !a.is_empty() && IGNORED_APPS.iter().any(|i| normalise_app(i) == a)
}

#[derive(Debug, Clone, Default)]
pub struct ExclusionSet {
    rules: Vec<Rule>,
}

impl ExclusionSet {
    pub fn new(rules: Vec<Rule>) -> Self {
        ExclusionSet { rules }
    }

    /// Build from store rows, keeping global rules and those scoped to `task_id`.
    pub fn from_store(rows: &[Exclusion], task_id: Option<i64>) -> Self {
        let task_scope = task_id.map(|id| format!("task:{id}"));
        let rules = rows
            .iter()
            .filter(|e| e.scope == "global" || Some(&e.scope) == task_scope.as_ref())
            .map(|e| Rule::new(e.kind, &e.pattern, e.mode))
            .collect();
        ExclusionSet { rules }
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// The first rule that matches the active app or window title.
    pub fn matches(&self, app: &str, title: &str) -> Option<&Rule> {
        self.rules.iter().find(|r| r.matches(app, title))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handoff_and_system_prompts_are_ignored() {
        assert!(is_ignored_app("Handoff"));
        assert!(is_ignored_app("handoff"));
        assert!(is_ignored_app("UserNotificationCenter"));
        assert!(is_ignored_app("CONSENT.EXE"));
        assert!(!is_ignored_app("Safari"));
        assert!(!is_ignored_app("Handoff Notes"), "only exact names");
        assert!(!is_ignored_app(""));
    }

    fn set() -> ExclusionSet {
        ExclusionSet::new(vec![
            Rule::new(ExclusionKind::App, "Mail", ExclusionMode::Pause),
            Rule::new(ExclusionKind::App, "OUTLOOK.EXE", ExclusionMode::Pause),
            Rule::new(ExclusionKind::TitleRegex, r"payslip|salary", ExclusionMode::Pause),
            Rule::new(ExclusionKind::TitleRegex, "(unclosed", ExclusionMode::Pause),
        ])
    }

    #[test]
    fn app_rules_ignore_case_and_extension() {
        let s = set();
        assert!(s.matches("Mail", "Inbox").is_some());
        assert!(s.matches("mail", "Inbox").is_some());
        assert!(s.matches("Outlook", "Inbox").is_some());
        assert!(s.matches("outlook.exe", "Inbox").is_some());
        assert!(s.matches("Safari", "Inbox").is_none());
    }

    #[test]
    fn title_regex_is_case_insensitive() {
        let s = set();
        let r = s.matches("Safari", "March Payslip - Google Drive").unwrap();
        assert_eq!(r.kind, ExclusionKind::TitleRegex);
        assert_eq!(r.label(), "title ~ payslip|salary");
        assert!(s.matches("Safari", "SALARY review").is_some());
        assert!(s.matches("Safari", "Weather").is_none());
    }

    #[test]
    fn invalid_regex_falls_back_to_substring() {
        let s = set();
        assert!(s.matches("Safari", "the (UNCLOSED bracket").is_some());
    }

    #[test]
    fn scope_filtering() {
        let rows = vec![
            Exclusion {
                id: 1,
                scope: "global".into(),
                kind: ExclusionKind::App,
                pattern: "Mail".into(),
                mode: ExclusionMode::Pause,
            },
            Exclusion {
                id: 2,
                scope: "task:7".into(),
                kind: ExclusionKind::App,
                pattern: "Slack".into(),
                mode: ExclusionMode::Pause,
            },
        ];
        let global_only = ExclusionSet::from_store(&rows, Some(3));
        assert!(global_only.matches("Slack", "").is_none());
        let with_task = ExclusionSet::from_store(&rows, Some(7));
        assert!(with_task.matches("Slack", "").is_some());
        assert!(with_task.matches("Mail", "").is_some());
        assert!(ExclusionSet::default().is_empty());
    }
}
