//! Patch updates of installed series.
//!
//! Kybos only follows the last version component: a build of 4.2.3 is offered 4.2.4, never 4.3 or 5.0. New series are shown in the catalog but never installed automatically.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::library::InstalledBuild;
use crate::lts::is_lts;
use crate::release::{Artifact, Release, Target};
use crate::version::{Series, Version};

/// A newer patch release of a series the user has installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateCandidate {
    /// The series.
    pub series: Series,
    /// Newest installed version of the series.
    pub installed: Version,
    /// Newest published version of the series.
    pub available: Version,
    /// Whether the series is LTS and may be updated automatically.
    pub lts: bool,
    /// Archive to install.
    pub artifact: Artifact,
    /// URL of the checksum list of the release.
    pub checksum_url: Option<String>,
}

/// Compares installed builds with published releases and returns one candidate per series that has a newer stable patch release for `target`.
///
/// Builds made for other targets are ignored. `extra_lts` lists series the user marked as LTS.
#[must_use]
pub fn find_patch_updates(
    installed: &[InstalledBuild],
    releases: &[Release],
    target: Target,
    extra_lts: &[Series],
) -> Vec<UpdateCandidate> {
    let mut newest_installed: BTreeMap<Series, Version> = BTreeMap::new();
    for build in installed.iter().filter(|b| b.target.os == target.os) {
        newest_installed
            .entry(build.series())
            .and_modify(|v| *v = (*v).max(build.version))
            .or_insert(build.version);
    }
    newest_installed
        .into_iter()
        .filter_map(|(series, installed)| {
            let in_series = || {
                releases
                    .iter()
                    .filter(move |r| r.version.series() == series && r.version.is_stable())
            };
            let latest_patch = in_series().map(|r| r.version.patch).max();
            let release = in_series()
                .filter(|r| r.artifact_for(target).is_some())
                .max_by_key(|r| r.version)?;
            if release.version <= installed {
                return None;
            }
            Some(UpdateCandidate {
                series,
                installed,
                available: release.version,
                lts: is_lts(series, latest_patch, extra_lts),
                artifact: release.artifact_for(target)?.clone(),
                checksum_url: release.checksum_url.clone(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{BuildId, BuildSource};
    use crate::release::{Arch, ArchiveFormat, Os};
    use std::path::PathBuf;

    const LINUX: Target = Target {
        os: Os::Linux,
        arch: Arch::X64,
    };

    fn release(version: &str, targets: &[Target]) -> Release {
        Release {
            version: version.parse().unwrap(),
            artifacts: targets
                .iter()
                .map(|t| Artifact {
                    file_name: format!("blender-{version}-{t}.tar.xz"),
                    url: format!("https://example/{version}"),
                    target: *t,
                    format: ArchiveFormat::TarXz,
                    size: None,
                    published: None,
                })
                .collect(),
            checksum_url: None,
        }
    }

    fn installed(version: &str) -> InstalledBuild {
        InstalledBuild {
            id: BuildId(version.into()),
            version: version.parse().unwrap(),
            target: LINUX,
            path: PathBuf::new(),
            label: None,
            favorite: false,
            launch: None,
            source: BuildSource::Imported,
            installed_at: 0,
        }
    }

    #[test]
    fn offers_only_patch_releases() {
        let releases = [
            release("4.2.3", &[LINUX]),
            release("4.2.4", &[LINUX]),
            release("4.3.0", &[LINUX]),
            release("5.3.1", &[LINUX]),
        ];
        let updates = find_patch_updates(&[installed("4.2.3")], &releases, LINUX, &[]);
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].available, Version::new(4, 2, 4));
        assert!(updates[0].lts);
    }

    #[test]
    fn ignores_up_to_date_and_other_platform_releases() {
        let windows = Target {
            os: Os::Windows,
            arch: Arch::X64,
        };
        let releases = [release("4.3.1", &[LINUX]), release("4.3.2", &[windows])];
        assert!(find_patch_updates(&[installed("4.3.1")], &releases, LINUX, &[]).is_empty());
    }

    #[test]
    fn uses_newest_installed_build_of_series() {
        let releases = [release("4.4.2", &[LINUX]), release("4.4.3", &[LINUX])];
        let builds = [installed("4.4.1"), installed("4.4.3")];
        assert!(find_patch_updates(&builds, &releases, LINUX, &[]).is_empty());
        let updates = find_patch_updates(&builds[..1], &releases, LINUX, &[]);
        assert_eq!(updates[0].available, Version::new(4, 4, 3));
        assert!(!updates[0].lts);
    }

    #[test]
    fn release_candidates_are_not_updates() {
        let releases = [release("2.80rc3", &[LINUX])];
        assert!(find_patch_updates(&[installed("2.80rc1")], &releases, LINUX, &[]).is_empty());
    }
}
