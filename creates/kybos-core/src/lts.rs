//! Long-term support series detection.
//!
//! download.blender.org does not mark LTS releases, and blender.org sits behind a bot challenge, so the launcher combines a list of known LTS series, a patch-count heuristic and series the user marks by hand.

use crate::version::Series;

/// Series that Blender published as LTS.
pub const KNOWN_LTS: [Series; 6] = [
    Series::new(2, 83),
    Series::new(2, 93),
    Series::new(3, 3),
    Series::new(3, 6),
    Series::new(4, 2),
    Series::new(4, 5),
];

/// A series whose latest patch number reaches this value is treated as LTS.
///
/// Regular series get at most four corrective releases; LTS series keep receiving patches for two years.
pub const LTS_PATCH_THRESHOLD: u32 = 5;

/// Decides whether `series` is a long-term support series.
///
/// `latest_patch` is the highest published patch number of the series, if known; `extra` lists series the user marked as LTS.
#[must_use]
pub fn is_lts(series: Series, latest_patch: Option<u32>, extra: &[Series]) -> bool {
    KNOWN_LTS.contains(&series)
        || extra.contains(&series)
        || latest_patch.is_some_and(|patch| patch >= LTS_PATCH_THRESHOLD)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_series() {
        assert!(is_lts(Series::new(4, 2), None, &[]));
        assert!(!is_lts(Series::new(4, 3), Some(2), &[]));
    }

    #[test]
    fn heuristic_and_overrides() {
        assert!(is_lts(Series::new(5, 2), Some(5), &[]));
        assert!(!is_lts(Series::new(5, 1), Some(2), &[]));
        assert!(is_lts(Series::new(5, 1), Some(2), &[Series::new(5, 1)]));
    }
}
