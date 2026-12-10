//! Published Blender releases and the names of their archives.
//!
//! download.blender.org names archives `blender-<version>-<platform>.<ext>`. The platform part changed over the years (`windows64`, `windows-x64`, `linux-glibc217-x86_64`, `macOS`, `macos-arm64`), and [`parse_artifact_name`] understands all of them.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::version::Version;

/// Operating system a build runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    /// Microsoft Windows.
    Windows,
    /// Apple macOS.
    #[serde(rename = "macos")]
    MacOs,
    /// Linux.
    Linux,
}

impl Os {
    /// The operating system this binary was compiled for.
    #[must_use]
    pub const fn host() -> Self {
        if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }

    /// Short lowercase name used in archive and folder names.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::MacOs => "macos",
            Self::Linux => "linux",
        }
    }
}

/// CPU architecture a build runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Arch {
    /// 64-bit x86.
    X64,
    /// 64-bit ARM.
    Arm64,
    /// 32-bit x86, published only for old releases.
    X86,
}

impl Arch {
    /// The architecture this binary was compiled for.
    #[must_use]
    pub const fn host() -> Self {
        if cfg!(target_arch = "aarch64") {
            Self::Arm64
        } else if cfg!(target_arch = "x86") {
            Self::X86
        } else {
            Self::X64
        }
    }

    /// Short lowercase name used in archive and folder names.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::X64 => "x64",
            Self::Arm64 => "arm64",
            Self::X86 => "x86",
        }
    }
}

/// An operating system and architecture pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Target {
    /// Operating system.
    pub os: Os,
    /// CPU architecture.
    pub arch: Arch,
}

impl Target {
    /// The target this binary was compiled for.
    #[must_use]
    pub const fn host() -> Self {
        Self {
            os: Os::host(),
            arch: Arch::host(),
        }
    }

    /// Returns `true` if a build for `self` runs on the host.
    ///
    /// Apple silicon runs x64 builds through Rosetta and Windows on ARM emulates x64, so an ARM host also accepts x64 builds.
    #[must_use]
    pub fn runs_on_host(self) -> bool {
        let host = Self::host();
        self.os == host.os
            && (self.arch == host.arch || (host.arch == Arch::Arm64 && self.arch == Arch::X64))
    }
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{}", self.os.slug(), self.arch.slug())
    }
}

/// Container format of a published archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ArchiveFormat {
    /// `.zip`, used for Windows portable builds.
    Zip,
    /// `.tar.xz`, used for Linux builds.
    TarXz,
    /// `.tar.bz2`, used for Linux builds before 2.83.
    TarBz2,
    /// `.dmg`, used for macOS builds.
    Dmg,
}

impl ArchiveFormat {
    /// File name extension including the leading dot.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Zip => ".zip",
            Self::TarXz => ".tar.xz",
            Self::TarBz2 => ".tar.bz2",
            Self::Dmg => ".dmg",
        }
    }

    const ALL: [Self; 4] = [Self::Zip, Self::TarXz, Self::TarBz2, Self::Dmg];
}

/// The parts of an archive file name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArtifactName {
    /// Blender version in the archive.
    pub version: Version,
    /// Platform the archive is built for.
    pub target: Target,
    /// Container format.
    pub format: ArchiveFormat,
}

/// Parses an archive file name such as `blender-4.2.3-windows-x64.zip`.
///
/// Returns `None` for names that are not portable Blender archives, including installers (`.msi`, `.msix`), checksum files and add-on bundles.
#[must_use]
pub fn parse_artifact_name(file_name: &str) -> Option<ArtifactName> {
    let rest = file_name.strip_prefix("blender-")?;
    let format = ArchiveFormat::ALL
        .into_iter()
        .find(|format| rest.ends_with(format.extension()))?;
    let stem = rest.strip_suffix(format.extension())?;
    let (version, platform) = stem.split_once('-')?;
    let version: Version = version.parse().ok()?;
    let target = parse_platform(platform)?;
    Some(ArtifactName {
        version,
        target,
        format,
    })
}

/// Parses the platform part of an archive name, e.g. `windows-x64` or `linux-glibc217-x86_64`.
fn parse_platform(platform: &str) -> Option<Target> {
    let lower = platform.to_ascii_lowercase();
    let os = if lower.starts_with("windows") {
        Os::Windows
    } else if lower.starts_with("linux") {
        Os::Linux
    } else if lower.starts_with("macos") || lower.starts_with("osx") || lower.starts_with("darwin")
    {
        Os::MacOs
    } else {
        return None;
    };
    let arch = if lower.contains("arm64") || lower.contains("aarch64") {
        Arch::Arm64
    } else if lower.contains("x64") || lower.contains("x86_64") || lower.ends_with("64") {
        Arch::X64
    } else if lower.contains("i686") || lower.ends_with("32") || lower.contains("x86") {
        Arch::X86
    } else if os == Os::MacOs {
        // Old macOS archives (`macOS.dmg`) name no architecture and are Intel builds.
        Arch::X64
    } else {
        return None;
    };
    Some(Target { os, arch })
}

/// Parses the name of a per-release checksum file and returns the version it covers.
///
/// Releases since 2.83 publish `blender-<version>.sha256`; 2.80 to 2.82 published `release<digits>.sha256`, e.g. `release280.sha256` or `release280rc1.sha256`.
#[must_use]
pub fn parse_checksum_name(file_name: &str) -> Option<Version> {
    let stem = file_name.strip_suffix(".sha256")?;
    if let Some(version) = stem.strip_prefix("blender-") {
        return version.parse().ok();
    }
    let digits = stem.strip_prefix("release")?;
    let mut chars = digits.chars();
    let major = chars.next()?.to_digit(10)?;
    let rest: String = chars.collect();
    format!("{major}.{rest}").parse().ok()
}

/// One downloadable archive of a release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artifact {
    /// File name on the server.
    pub file_name: String,
    /// Absolute download URL.
    pub url: String,
    /// Platform the archive is built for.
    pub target: Target,
    /// Container format.
    pub format: ArchiveFormat,
    /// Size in bytes, if the index lists it.
    pub size: Option<u64>,
    /// Publication date as printed by the index, e.g. `16-Jul-2024 08:53`.
    pub published: Option<String>,
}

/// A published Blender version and its archives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    /// The version.
    pub version: Version,
    /// Archives for the platforms the release supports.
    pub artifacts: Vec<Artifact>,
    /// URL of the SHA-256 checksum list, if the release has one.
    pub checksum_url: Option<String>,
}

impl Release {
    /// Returns the best archive for `target`: an exact architecture match, else an x64 build an ARM host can emulate.
    #[must_use]
    pub fn artifact_for(&self, target: Target) -> Option<&Artifact> {
        self.artifacts
            .iter()
            .find(|a| a.target == target)
            .or_else(|| {
                (target.arch == Arch::Arm64)
                    .then(|| {
                        self.artifacts
                            .iter()
                            .find(|a| a.target.os == target.os && a.target.arch == Arch::X64)
                    })
                    .flatten()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(name: &str) -> (String, String, ArchiveFormat) {
        let a = parse_artifact_name(name).unwrap_or_else(|| panic!("{name} not parsed"));
        (a.version.to_string(), a.target.to_string(), a.format)
    }

    #[test]
    fn modern_names() {
        assert_eq!(
            parse("blender-4.2.3-windows-x64.zip"),
            ("4.2.3".into(), "windows-x64".into(), ArchiveFormat::Zip)
        );
        assert_eq!(
            parse("blender-5.3.0-windows-arm64.zip"),
            ("5.3.0".into(), "windows-arm64".into(), ArchiveFormat::Zip)
        );
        assert_eq!(
            parse("blender-4.2.9-linux-x64.tar.xz"),
            ("4.2.9".into(), "linux-x64".into(), ArchiveFormat::TarXz)
        );
        assert_eq!(
            parse("blender-4.5.12-macos-arm64.dmg"),
            ("4.5.12".into(), "macos-arm64".into(), ArchiveFormat::Dmg)
        );
    }

    #[test]
    fn legacy_names() {
        assert_eq!(
            parse("blender-2.83.0-windows64.zip"),
            ("2.83.0".into(), "windows-x64".into(), ArchiveFormat::Zip)
        );
        assert_eq!(
            parse("blender-2.83.0-linux64.tar.xz"),
            ("2.83.0".into(), "linux-x64".into(), ArchiveFormat::TarXz)
        );
        assert_eq!(
            parse("blender-2.80-linux-glibc217-x86_64.tar.bz2"),
            ("2.80".into(), "linux-x64".into(), ArchiveFormat::TarBz2)
        );
        assert_eq!(
            parse("blender-2.80-linux-glibc224-i686.tar.bz2"),
            ("2.80".into(), "linux-x86".into(), ArchiveFormat::TarBz2)
        );
        assert_eq!(
            parse("blender-2.80-windows32.zip"),
            ("2.80".into(), "windows-x86".into(), ArchiveFormat::Zip)
        );
        assert_eq!(
            parse("blender-2.83.0-macOS.dmg"),
            ("2.83.0".into(), "macos-x64".into(), ArchiveFormat::Dmg)
        );
        assert_eq!(
            parse("blender-2.80rc1-windows64.zip"),
            ("2.80rc1".into(), "windows-x64".into(), ArchiveFormat::Zip)
        );
    }

    #[test]
    fn ignores_non_archives() {
        for name in [
            "blender-4.2.3-windows-x64.msi",
            "blender-4.2.3-windows-x64.msix",
            "blender-4.2.3.sha256",
            "blender-4.2.3.md5",
            "add-ons-legacy-bundle.zip",
            "../",
        ] {
            assert!(parse_artifact_name(name).is_none(), "{name} parsed");
        }
    }

    #[test]
    fn checksum_names() {
        assert_eq!(
            parse_checksum_name("blender-4.2.9.sha256"),
            Some(Version::new(4, 2, 9))
        );
        assert_eq!(
            parse_checksum_name("release280.sha256"),
            Some(Version::new(2, 80, 0))
        );
        assert_eq!(
            parse_checksum_name("release280rc1.sha256").map(|v| v.to_string()),
            Some("2.80rc1".into())
        );
        assert_eq!(parse_checksum_name("blender-4.2.9.md5"), None);
    }

    #[test]
    fn arm_hosts_fall_back_to_x64() {
        let artifact = |target| Artifact {
            file_name: String::new(),
            url: String::new(),
            target,
            format: ArchiveFormat::Dmg,
            size: None,
            published: None,
        };
        let release = Release {
            version: Version::new(2, 83, 0),
            artifacts: vec![artifact(Target {
                os: Os::MacOs,
                arch: Arch::X64,
            })],
            checksum_url: None,
        };
        let arm = Target {
            os: Os::MacOs,
            arch: Arch::Arm64,
        };
        assert!(release.artifact_for(arm).is_some());
        let linux = Target {
            os: Os::Linux,
            arch: Arch::X64,
        };
        assert!(release.artifact_for(linux).is_none());
    }
}
