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
}
