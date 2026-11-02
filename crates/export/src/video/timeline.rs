//! The timeline: which steps the video shows, for how long, and what each says. Plain rules, so
//! the same guide and captions always make the same video (docs/plan-video.md, "Plan").

use crate::follow::Guide;
use std::path::PathBuf;

/// Seconds of the opening card (the task's name and how many steps).
pub const INTRO_SECS: f32 = 2.5;
/// Seconds of the closing card.
pub const OUTRO_SECS: f32 = 2.0;
/// A step is on screen for at least this long, and at most `MAX_STEP_SECS`.
pub const MIN_STEP_SECS: f32 = 2.2;
pub const MAX_STEP_SECS: f32 = 4.5;
/// The whole video aims to stay under this.
pub const MAX_SECS: f32 = 90.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Overview {
    pub title: String,
    /// "9 steps", under the title on the opening card.
    pub subtitle: String,
    pub shots: Vec<Shot>,
    /// Steps done only sometimes that were left out to keep the video short.
    pub left_out: usize,
}

/// One step on screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Shot {
    /// The step's number in the guide (unchanged when others are left out).
    pub number: usize,
    /// How many steps the guide has.
    pub of: usize,
    pub caption: String,
    /// "Only sometimes: when the invoice is over 10,000" or "One of 2 ways, depending on the case".
    pub tag: Option<String>,
    pub image: Option<PathBuf>,
    /// The first click, in the screenshot's pixels: where the camera goes.
    pub click: Option<[f32; 2]>,
    /// A drag's clip, played instead of the camera move.
    pub clip: Option<PathBuf>,
    pub secs: f32,
}

/// How long a step with this caption stays on screen: long enough to read it.
pub fn step_secs(caption: &str) -> f32 {
    let words = caption.split_whitespace().count() as f32;
    (1.6 + 0.33 * words).clamp(MIN_STEP_SECS, MAX_STEP_SECS)
}

impl Overview {
    pub fn secs(&self) -> f32 {
        INTRO_SECS + OUTRO_SECS + self.shots.iter().map(|s| s.secs).sum::<f32>()
    }
}

/// The video for `guide`, one caption per page of the guide (missing captions are the titles).
pub fn plan(guide: &Guide, captions: &[String]) -> Overview {
    let of = guide.pages.len();
    let mut shots: Vec<(bool, Shot)> = guide
        .pages
        .iter()
        .enumerate()
        .filter_map(|(i, page)| {
            let step = page.choices.first()?;
            let caption = captions.get(i).cloned().filter(|c| !c.trim().is_empty()).unwrap_or_else(|| step.title.clone());
            let tag = match page.kind.as_str() {
                "conditional" => Some(match page.condition.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
                    Some(c) => format!("Only sometimes: {}", c.trim_end_matches('.')),
                    None => "Only sometimes".to_string(),
                }),
                "alternatives" if page.choices.len() > 1 => Some(format!("One of {} ways, depending on the case", page.choices.len())),
                _ => None,
            };
            Some((
                page.kind == "conditional",
                Shot {
                    number: i + 1,
                    of,
                    secs: step_secs(&caption),
                    caption,
                    tag,
                    image: step.image.as_ref().map(PathBuf::from),
                    click: step.clicks.first().copied(),
                    clip: step.clip.as_ref().map(PathBuf::from),
                },
            ))
        })
        .collect();

    let total = |shots: &[(bool, Shot)]| INTRO_SECS + OUTRO_SECS + shots.iter().map(|(_, s)| s.secs).sum::<f32>();
    // Too long: steps done only sometimes go first, then every step gets shorter, but never
    // shorter than it takes to read a short caption.
    let mut left_out = 0;
    if total(&shots) > MAX_SECS {
        let before = shots.len();
        shots.retain(|(sometimes, _)| !sometimes);
        left_out = before - shots.len();
    }
    let over = total(&shots) - MAX_SECS;
    if over > 0.0 {
        let room: f32 = shots.iter().map(|(_, s)| s.secs - MIN_STEP_SECS).sum();
        if room > 0.0 {
            let keep = (1.0 - over / room).max(0.0);
            for (_, s) in &mut shots {
                s.secs = MIN_STEP_SECS + (s.secs - MIN_STEP_SECS) * keep;
            }
        }
    }

    Overview {
        title: guide.title.clone(),
        subtitle: if of == 1 { "1 step".to_string() } else { format!("{of} steps") },
        shots: shots.into_iter().map(|(_, s)| s).collect(),
        left_out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::follow::{FollowStep, Page};

    fn step(title: &str) -> FollowStep {
        FollowStep {
            title: title.into(),
            detail: String::new(),
            app: "Safari".into(),
            window_title: String::new(),
            image: None,
            notes: Vec::new(),
            scrolls: Vec::new(),
            targets: Vec::new(),
            duration_ms: None,
            clicks: vec![[120.0, 40.0]],
            clip: None,
        }
    }

    fn guide(kinds: &[&str]) -> Guide {
        Guide {
            title: "Monthly supplier invoices".into(),
            dir: String::new(),
            prerequisites: Vec::new(),
            pages: kinds
                .iter()
                .enumerate()
                .map(|(i, k)| Page {
                    kind: k.to_string(),
                    condition: (*k == "conditional").then(|| "When the total is over 10,000.".to_string()),
                    how_often: None,
                    choices: if *k == "alternatives" { vec![step("Pay by card"), step("Pay by transfer")] } else { vec![step(&format!("Step {i}"))] },
                })
                .collect(),
            pack: Vec::new(),
        }
    }

    #[test]
    fn longer_captions_stay_longer_within_limits() {
        assert_eq!(step_secs("Open"), MIN_STEP_SECS);
        assert!(step_secs("Open the supplier portal in Safari now") > step_secs("Open the portal"));
        assert_eq!(step_secs(&"word ".repeat(40)), MAX_STEP_SECS);
    }

    #[test]
    fn each_page_is_a_shot_with_its_caption_or_title() {
        let g = guide(&["core", "conditional", "alternatives"]);
        let o = plan(&g, &["Open the portal".into(), String::new()]);
        assert_eq!(o.subtitle, "3 steps");
        assert_eq!(o.shots.len(), 3);
        assert_eq!(o.shots[0].caption, "Open the portal");
        assert_eq!(o.shots[1].caption, "Step 1", "an empty caption falls back to the title");
        assert_eq!(o.shots[2].caption, "Pay by card");
        assert_eq!(o.shots[1].tag.as_deref(), Some("Only sometimes: When the total is over 10,000"));
        assert_eq!(o.shots[2].tag.as_deref(), Some("One of 2 ways, depending on the case"));
        assert_eq!(o.shots[0].click, Some([120.0, 40.0]));
        assert_eq!((o.shots[2].number, o.shots[2].of), (3, 3));
    }

    #[test]
    fn a_long_guide_leaves_out_sometimes_steps_first_then_shortens() {
        let mut kinds = vec!["core"; 20];
        kinds.extend(vec!["conditional"; 10]);
        // Seven-word captions: about 3.9 s a step, 30 steps are well over 90 s.
        let captions = vec!["Open the supplier portal in Safari now".to_string(); 30];
        let o = plan(&guide(&kinds), &captions);
        assert_eq!(o.left_out, 10);
        assert_eq!(o.shots.len(), 20);
        assert!(o.secs() <= MAX_SECS + 0.01, "{}", o.secs());
        assert!(o.shots.iter().all(|s| s.secs >= MIN_STEP_SECS));
        // Numbers stay those of the guide.
        assert_eq!(o.shots.last().unwrap().number, 20);
        assert_eq!(o.shots[0].of, 30);
    }

    #[test]
    fn a_very_long_guide_keeps_every_step_at_the_shortest() {
        let o = plan(&guide(&vec!["core"; 60]), &[]);
        assert_eq!(o.shots.len(), 60);
        assert!(o.shots.iter().all(|s| (s.secs - MIN_STEP_SECS).abs() < 0.001));
    }

    #[test]
    fn a_short_guide_is_left_as_it_is() {
        let o = plan(&guide(&["core", "conditional"]), &[]);
        assert_eq!(o.left_out, 0);
        assert_eq!(o.shots.len(), 2);
    }
}
