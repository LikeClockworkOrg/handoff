use serde::{Deserialize, Serialize};

/// A stretch with no frames or events, long enough to be a break rather than reading time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gap {
    pub start: i64,
    pub end: i64,
}

impl Gap {
    pub fn len_ms(&self) -> i64 {
        self.end - self.start
    }
}

/// Find gaps of at least `threshold_ms` between consecutive activity timestamps, bounded by the
/// run's start and end. `covered` lists pause intervals already recorded; gaps that overlap
/// one are dropped so the user is not asked twice.
pub fn idle_gaps(
    mut timestamps: Vec<i64>,
    run_start: i64,
    run_end: i64,
    threshold_ms: i64,
    covered: &[(i64, i64)],
) -> Vec<Gap> {
    timestamps.push(run_start);
    timestamps.push(run_end);
    timestamps.sort_unstable();
    timestamps.dedup();
    timestamps
        .windows(2)
        .filter(|w| w[1] - w[0] >= threshold_ms)
        .map(|w| Gap {
            start: w[0],
            end: w[1],
        })
        .filter(|g| !covered.iter().any(|&(s, e)| s < g.end && e > g.start))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_long_gaps_only() {
        let ts = vec![1_000, 2_000, 400_000, 401_000, 900_000];
        let gaps = idle_gaps(ts, 0, 1_000_000, 300_000, &[]);
        assert_eq!(
            gaps,
            vec![
                Gap {
                    start: 2_000,
                    end: 400_000
                },
                Gap {
                    start: 401_000,
                    end: 900_000
                },
            ]
        );
        assert_eq!(gaps[0].len_ms(), 398_000);
    }

    #[test]
    fn gaps_at_the_edges_and_covered_ones() {
        let ts = vec![500_000];
        let gaps = idle_gaps(ts, 0, 1_000_000, 300_000, &[(600_000, 700_000)]);
        assert_eq!(
            gaps,
            vec![Gap {
                start: 0,
                end: 500_000
            }]
        );
    }

    #[test]
    fn empty_activity_is_one_gap() {
        let gaps = idle_gaps(vec![], 0, 10_000, 5_000, &[]);
        assert_eq!(gaps.len(), 1);
        assert!(idle_gaps(vec![], 0, 1_000, 5_000, &[]).is_empty());
    }
}
