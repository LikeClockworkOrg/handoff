use serde::{Deserialize, Serialize};

/// "Usually takes" statistics over the active durations of a task's finalised runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DurationStats {
    pub count: usize,
    pub median_ms: i64,
    pub min_ms: i64,
    pub max_ms: i64,
    /// Only present with four or more runs.
    pub p25_ms: Option<i64>,
    pub p75_ms: Option<i64>,
}

fn percentile(sorted: &[i64], p: f64) -> i64 {
    if sorted.len() == 1 {
        return sorted[0];
    }
    let rank = p * (sorted.len() - 1) as f64;
    let lo = rank.floor() as usize;
    let hi = rank.ceil() as usize;
    let frac = rank - lo as f64;
    (sorted[lo] as f64 + (sorted[hi] - sorted[lo]) as f64 * frac).round() as i64
}

/// Compute statistics over active durations in milliseconds. Returns `None` for no runs.
pub fn stats(durations: &[i64]) -> Option<DurationStats> {
    if durations.is_empty() {
        return None;
    }
    let mut sorted: Vec<i64> = durations.iter().map(|d| (*d).max(0)).collect();
    sorted.sort_unstable();
    let quartiles = sorted.len() >= 4;
    Some(DurationStats {
        count: sorted.len(),
        median_ms: percentile(&sorted, 0.5),
        min_ms: sorted[0],
        max_ms: sorted[sorted.len() - 1],
        p25_ms: quartiles.then(|| percentile(&sorted, 0.25)),
        p75_ms: quartiles.then(|| percentile(&sorted, 0.75)),
    })
}

/// Human wording for a duration, e.g. "14 min", "1 h 05 min", "40 s".
pub fn humanize_ms(ms: i64) -> String {
    let secs = (ms.max(0) + 500) / 1000;
    let (h, m, s) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    if h > 0 {
        format!("{h} h {m:02} min")
    } else if m > 0 {
        format!("{m} min")
    } else {
        format!("{s} s")
    }
}

/// How often a task is done, from when its runs started: "monthly", "weekly". `None` with fewer
/// than three runs or when they all fall within a week, which says nothing about a rhythm.
pub fn cadence(starts: &[i64]) -> Option<&'static str> {
    const DAY: f64 = 86_400_000.0;
    let mut s = starts.to_vec();
    s.sort_unstable();
    if s.len() < 3 || (s[s.len() - 1] - s[0]) as f64 / DAY < 7.0 {
        return None;
    }
    let mut gaps: Vec<f64> = s.windows(2).map(|w| (w[1] - w[0]) as f64 / DAY).collect();
    gaps.sort_by(|a, b| a.total_cmp(b));
    let median = gaps[gaps.len() / 2];
    Some(match median {
        d if d < 1.5 => "daily",
        d if d < 4.5 => "a few times a week",
        d if d < 10.0 => "weekly",
        d if d < 20.0 => "every two weeks",
        d if d < 45.0 => "monthly",
        d if d < 120.0 => "quarterly",
        d if d < 270.0 => "twice a year",
        _ => "yearly",
    })
}

/// One-line summary for the Library screen, e.g. "usually takes 14 min (9 to 22), 5 runs".
pub fn summary_line(stats: &DurationStats) -> String {
    let median = humanize_ms(stats.median_ms);
    match stats.count {
        1 => format!("took {median} (1 run)"),
        n => {
            let (min, max) = (humanize_ms(stats.min_ms), humanize_ms(stats.max_ms));
            if min == max {
                // Every run took about as long: "1 min (1 min to 1 min)" says nothing.
                format!("usually takes {median}, {n} runs")
            } else {
                format!("usually takes {median} ({min} to {max}), {n} runs")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_that_rounds_to_one_value_is_left_out() {
        let s = stats(&[62_000, 75_000, 80_000]).unwrap();
        assert_eq!(summary_line(&s), "usually takes 1 min, 3 runs");
        let s = stats(&[9 * 60_000, 14 * 60_000, 22 * 60_000]).unwrap();
        assert_eq!(summary_line(&s), "usually takes 14 min (9 min to 22 min), 3 runs");
    }

    #[test]
    fn empty_is_none() {
        assert!(stats(&[]).is_none());
    }

    #[test]
    fn single_run() {
        let s = stats(&[120_000]).unwrap();
        assert_eq!(s.count, 1);
        assert_eq!(s.median_ms, 120_000);
        assert_eq!(s.min_ms, 120_000);
        assert_eq!(s.max_ms, 120_000);
        assert_eq!(s.p25_ms, None);
        assert_eq!(summary_line(&s), "took 2 min (1 run)");
    }

    #[test]
    fn median_and_quartiles() {
        let s = stats(&[600_000, 900_000, 1_320_000, 540_000, 840_000]).unwrap();
        assert_eq!(s.count, 5);
        assert_eq!(s.median_ms, 840_000);
        assert_eq!(s.min_ms, 540_000);
        assert_eq!(s.max_ms, 1_320_000);
        assert_eq!(s.p25_ms, Some(600_000));
        assert_eq!(s.p75_ms, Some(900_000));
        assert_eq!(
            summary_line(&s),
            "usually takes 14 min (9 min to 22 min), 5 runs"
        );
    }

    #[test]
    fn even_count_interpolates_median() {
        let s = stats(&[100, 200]).unwrap();
        assert_eq!(s.median_ms, 150);
        assert_eq!(s.p25_ms, None);
    }

    #[test]
    fn negative_durations_clamp_to_zero() {
        let s = stats(&[-5, 10]).unwrap();
        assert_eq!(s.min_ms, 0);
    }

    #[test]
    fn humanize() {
        assert_eq!(humanize_ms(0), "0 s");
        assert_eq!(humanize_ms(40_400), "40 s");
        assert_eq!(humanize_ms(59_600), "1 min");
        assert_eq!(humanize_ms(3_900_000), "1 h 05 min");
    }

    #[test]
    fn cadence_from_when_runs_started() {
        let day = 86_400_000i64;
        let at = |days: &[i64]| days.iter().map(|d| d * day).collect::<Vec<_>>();
        assert_eq!(cadence(&at(&[0, 31, 59, 90])), Some("monthly"));
        assert_eq!(cadence(&at(&[0, 7, 14, 21])), Some("weekly"));
        assert_eq!(cadence(&at(&[0, 1, 2, 3, 4, 7, 8])), Some("daily"));
        assert_eq!(cadence(&at(&[0, 91, 180])), Some("quarterly"));
        assert_eq!(cadence(&at(&[0, 30])), None, "two runs are not a rhythm");
        assert_eq!(cadence(&[0, 60_000, 120_000]), None, "all on one day");
    }
}
