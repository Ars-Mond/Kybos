//! Blender version numbers and release series.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Error returned when a string is not a Blender version or series.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0:?} is not a Blender version")]
pub struct ParseVersionError(pub String);

/// A `major.minor` release line such as `4.2`.
///
/// Patch releases of one series share their user configuration directory, so a series is the unit of updates and of profile import and export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Series {
    /// Major version number.
    pub major: u32,
    /// Minor version number, `80` in `2.80`.
    pub minor: u32,
}

impl Series {
    /// Creates a series from its two numbers.
    #[must_use]
    pub const fn new(major: u32, minor: u32) -> Self {
        Self { major, minor }
    }
}

impl fmt::Display for Series {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

impl FromStr for Series {
    type Err = ParseVersionError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let err = || ParseVersionError(s.to_owned());
        let (major, minor) = s.trim().split_once('.').ok_or_else(err)?;
        Ok(Self {
            major: major.parse().map_err(|_| err())?,
            minor: minor.parse().map_err(|_| err())?,
        })
    }
}

impl Serialize for Series {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Series {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// Release stage of a version.
///
/// The variant order is the sort order: a release candidate precedes its final release, and a lettered revision such as `2.79b` follows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Stage {
    /// A release candidate such as `2.80rc1`.
    ReleaseCandidate(u32),
    /// A final release.
    Final,
    /// A lettered re-release such as `2.79b`.
    Revision(char),
}

/// A Blender version such as `4.2.3`, `2.79b` or `2.80rc1`.
///
/// Versions order numerically by major, minor and patch number, then by [`Stage`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    /// Major version number.
    pub major: u32,
    /// Minor version number.
    pub minor: u32,
    /// Patch number; `0` when the version string has none.
    pub patch: u32,
    /// Release stage.
    pub stage: Stage,
}

impl Version {
    /// Creates a final release version.
    #[must_use]
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
            stage: Stage::Final,
        }
    }

    /// Returns the release series the version belongs to.
    #[must_use]
    pub const fn series(&self) -> Series {
        Series::new(self.major, self.minor)
    }

    /// Returns `true` for final releases and lettered revisions, `false` for release candidates.
    #[must_use]
    pub const fn is_stable(&self) -> bool {
        !matches!(self.stage, Stage::ReleaseCandidate(_))
    }
}

/// Splits leading ASCII digits off `s` and parses them.
fn take_number(s: &str) -> Option<(u32, &str)> {
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    if end == 0 {
        return None;
    }
    let (digits, rest) = s.split_at(end);
    Some((digits.parse().ok()?, rest))
}

impl FromStr for Version {
    type Err = ParseVersionError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let err = || ParseVersionError(s.to_owned());
        let (major, rest) = take_number(s.trim()).ok_or_else(err)?;
        let rest = rest.strip_prefix('.').ok_or_else(err)?;
        let (minor, rest) = take_number(rest).ok_or_else(err)?;
        let (patch, rest) = match rest.strip_prefix('.') {
            Some(tail) => take_number(tail).ok_or_else(err)?,
            None => (0, rest),
        };
        let stage = if rest.is_empty() {
            Stage::Final
        } else if let Some(number) = rest.strip_prefix("rc") {
            let (n, tail) = take_number(number).ok_or_else(err)?;
            if !tail.is_empty() {
                return Err(err());
            }
            Stage::ReleaseCandidate(n)
        } else {
            let mut chars = rest.chars();
            match (chars.next(), chars.next()) {
                (Some(letter), None) if letter.is_ascii_lowercase() => Stage::Revision(letter),
                _ => return Err(err()),
            }
        };
        Ok(Self {
            major,
            minor,
            patch,
            stage,
        })
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)?;
        // Releases before 2.83 were published without a patch component (2.80, 2.79b).
        let legacy = self.major < 2 || (self.major == 2 && self.minor < 83);
        if self.patch != 0 || !legacy {
            write!(f, ".{}", self.patch)?;
        }
        match self.stage {
            Stage::Final => Ok(()),
            Stage::ReleaseCandidate(n) => write!(f, "rc{n}"),
            Stage::Revision(letter) => write!(f, "{letter}"),
        }
    }
}

impl Serialize for Version {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Version {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        s.parse().unwrap()
    }

    #[test]
    fn parses_modern_versions() {
        assert_eq!(v("4.2.3"), Version::new(4, 2, 3));
        assert_eq!(v("5.3.10"), Version::new(5, 3, 10));
    }

    #[test]
    fn parses_legacy_versions() {
        assert_eq!(v("2.80"), Version::new(2, 80, 0));
        assert_eq!(v("2.79b").stage, Stage::Revision('b'));
        assert_eq!(v("2.80rc2").stage, Stage::ReleaseCandidate(2));
    }

    #[test]
    fn rejects_garbage() {
        for bad in [
            "",
            "4",
            "4.",
            "x.2",
            "4.2.x",
            "4.2.3-beta",
            "2.79bb",
            "4.2rc",
        ] {
            assert!(bad.parse::<Version>().is_err(), "{bad} parsed");
        }
    }

    #[test]
    fn orders_by_number_then_stage() {
        assert!(v("4.2.10") > v("4.2.9"));
        assert!(v("2.80rc3") < v("2.80"));
        assert!(v("2.79") < v("2.79a"));
        assert!(v("2.79b") < v("2.80rc1"));
        assert!(v("4.5.0") < v("5.0.0"));
    }

    #[test]
    fn displays_like_blender() {
        for text in ["4.2.3", "2.80", "2.79b", "2.80rc1", "2.83.0", "5.0.0"] {
            assert_eq!(v(text).to_string(), text);
        }
    }

    #[test]
    fn series_roundtrip() {
        let series: Series = "4.2".parse().unwrap();
        assert_eq!(series, Series::new(4, 2));
        assert_eq!(series.to_string(), "4.2");
        assert_eq!(Series::new(2, 80).to_string(), "2.80");
        assert_eq!(v("4.2.3").series(), series);
    }

    #[test]
    fn serde_uses_strings() {
        let json = serde_json::to_string(&v("4.2.3")).unwrap();
        assert_eq!(json, "\"4.2.3\"");
        let back: Version = serde_json::from_str(&json).unwrap();
        assert_eq!(back, v("4.2.3"));
    }
}
