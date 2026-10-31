//! Testing a guide by following it: a recording made by someone following the guide is compared
//! with the guide's steps, with the same alignment procedures are built with. What comes out is
//! for the guide's author: steps the follower could not find (or did not need), steps they had
//! to add, and steps that took them much longer.

use crate::duration::humanize_ms;
use crate::procedure::{build, RunStep, RunSteps};
use serde::Serialize;
use std::collections::HashMap;

/// A step of the guide, as the follow window read it.
#[derive(Debug, Clone)]
pub struct GuideStep {
    pub title: String,
    pub app: String,
    pub window_title: String,
    pub targets: Vec<String>,
    pub duration_ms: Option<i64>,
    /// Done only sometimes, or one of several ways: not doing it is not a finding.
    pub optional: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingKind {
    /// In the guide, not in what the follower did.
    NotFound,
    /// Done by the follower, not in the guide.
    Added,
    /// Took the follower much longer than the guide says.
    Slow,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Finding {
    pub kind: FindingKind,
    /// The guide's step number (from 1), for steps of the guide.
    pub step: Option<usize>,
    pub title: String,
    /// In words, for the report: "6 min, against about 1 min in the guide".
    pub detail: String,
}

/// A follower's step took this many times as long as the guide's, and at least a minute more.
const SLOW_TIMES: i64 = 3;
const SLOW_EXTRA_MS: i64 = 60_000;

/// Compare a run made following the guide with the guide's steps.
pub fn compare(guide: &[GuideStep], run: &RunSteps) -> Vec<Finding> {
    // The guide as a run of its own, before the follower's, with step ids that cannot clash.
    let guide_run = RunSteps {
        run_id: i64::MIN,
        started_at: run.started_at - 1,
        steps: guide
            .iter()
            .enumerate()
            .map(|(i, g)| RunStep {
                run_id: i64::MIN,
                step_id: -(i as i64) - 1,
                started_at: i as i64,
                ended_at: i as i64 + g.duration_ms.unwrap_or(0),
                app: g.app.clone(),
                window_title: g.window_title.clone(),
                title: g.title.clone(),
                description: String::new(),
                targets: g.targets.clone(),
                shortcuts: Vec::new(),
                notes: Vec::new(),
                frame_id: None,
                confidence: None,
                wait_ms: 0,
            })
            .collect(),
    };
    let follower: HashMap<i64, &RunStep> = run.steps.iter().map(|s| (s.step_id, s)).collect();
    let p = build(0, &[guide_run, run.clone()], &[], 0);
    let mut out = Vec::new();
    for s in &p.steps {
        let guide_member = s.members.iter().find(|m| **m < 0).map(|m| (-*m - 1) as usize);
        let run_member = s.members.iter().find_map(|m| follower.get(m));
        match (guide_member, run_member) {
            (Some(g), None) if !guide[g].optional => out.push(Finding {
                kind: FindingKind::NotFound,
                step: Some(g + 1),
                title: guide[g].title.clone(),
                detail: "In the guide, but not done when following it: either it could not be found, or it was not needed.".into(),
            }),
            (None, Some(r)) => out.push(Finding {
                kind: FindingKind::Added,
                step: None,
                title: r.title.clone(),
                detail: format!("Done when following the guide, but not in it{}.", if r.app.is_empty() { String::new() } else { format!(" (in {})", r.app) }),
            }),
            (Some(g), Some(r)) => {
                let took = r.ended_at - r.started_at;
                if let Some(usual) = guide[g].duration_ms.filter(|d| *d > 0) {
                    if took > usual * SLOW_TIMES && took > usual + SLOW_EXTRA_MS {
                        out.push(Finding {
                            kind: FindingKind::Slow,
                            step: Some(g + 1),
                            title: guide[g].title.clone(),
                            detail: format!("Took {}, against about {} in the guide.", humanize_ms(took), humanize_ms(usual)),
                        });
                    }
                }
            }
            _ => {}
        }
    }
    out.sort_by_key(|f| (f.step.unwrap_or(usize::MAX), f.kind as u8));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(title: &str, window: &str, target: &str, ms: i64) -> GuideStep {
        GuideStep {
            title: title.into(),
            app: "Safari".into(),
            window_title: window.into(),
            targets: vec![target.into()],
            duration_ms: Some(ms),
            optional: false,
        }
    }

    fn r(id: i64, at: i64, ms: i64, title: &str, app: &str, window: &str, target: &str) -> RunStep {
        RunStep {
            run_id: 9,
            step_id: id,
            started_at: at,
            ended_at: at + ms,
            app: app.into(),
            window_title: window.into(),
            title: title.into(),
            description: String::new(),
            targets: vec![target.into()],
            shortcuts: Vec::new(),
            notes: Vec::new(),
            frame_id: None,
            confidence: None,
            wait_ms: 0,
        }
    }

    #[test]
    fn finds_steps_not_found_added_and_slow() {
        let guide = [
            g("Open the supplier", "Suppliers", "Open Acme", 10_000),
            g("Approve the supplier", "Acme Ltd – Supplier", "Approve supplier", 20_000),
            g("Send the confirmation", "Acme Ltd – Supplier", "Send confirmation", 10_000),
        ];
        // The follower logged in to the VPN first, took six minutes to approve, and never sent
        // the confirmation.
        let run = RunSteps {
            run_id: 9,
            started_at: 1_000_000,
            steps: vec![
                r(1, 1_000_000, 30_000, "Connect to the VPN", "Cisco Secure Client", "VPN", "Connect"),
                r(2, 1_030_000, 10_000, "Open Acme", "Safari", "Suppliers", "Open Acme"),
                r(3, 1_040_000, 360_000, "Approve Acme", "Safari", "Acme Ltd – Supplier", "Approve supplier"),
            ],
        };
        let f = compare(&guide, &run);
        let kinds: Vec<(FindingKind, Option<usize>, &str)> = f.iter().map(|x| (x.kind, x.step, x.title.as_str())).collect();
        assert_eq!(
            kinds,
            [
                (FindingKind::Slow, Some(2), "Approve the supplier"),
                (FindingKind::NotFound, Some(3), "Send the confirmation"),
                (FindingKind::Added, None, "Connect to the VPN"),
            ]
        );
        assert_eq!(f[0].detail, "Took 6 min, against about 20 s in the guide.");
    }

    #[test]
    fn optional_steps_left_out_are_not_findings() {
        let mut second = g("Ask Finance", "Approvals", "Send", 10_000);
        second.optional = true;
        let guide = [g("Open the supplier", "Suppliers", "Open Acme", 10_000), second];
        let run = RunSteps { run_id: 9, started_at: 100, steps: vec![r(1, 100, 10_000, "Open Acme", "Safari", "Suppliers", "Open Acme")] };
        assert!(compare(&guide, &run).is_empty());
    }
}
