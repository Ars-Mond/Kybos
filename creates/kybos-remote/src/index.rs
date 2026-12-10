//! Parsing of the directory listings served by download.blender.org.
//!
//! The server prints one entry per line inside `<pre>`: a link, the modification time and the size (`-` for folders).
//!
//! ```text
//! <a href="Blender4.2/">Blender4.2/</a>              21-Jul-2026 07:22       -
//! <a href="blender-4.2.0-linux-x64.tar.xz">blender-4.2.0-linux-x64.tar.xz</a>  16-Jul-2024 08:53  352269932
//! ```

use std::collections::BTreeMap;

use kybos_core::release::{parse_artifact_name, parse_checksum_name};
use kybos_core::{Artifact, Release, Series, Version};

/// One line of a directory listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexEntry {
    /// Entry name without the trailing slash of folders, percent-decoded.
    pub name: String,
    /// Whether the entry is a folder.
    pub is_dir: bool,
    /// Modification time as printed, e.g. `16-Jul-2024 08:53`.
    pub published: Option<String>,
    /// Size in bytes; `None` for folders.
    pub size: Option<u64>,
}

/// Parses a directory listing page. Links that leave the folder (`../`, absolute or external URLs, sort links) are skipped.
#[must_use]
pub fn parse_index(html: &str) -> Vec<IndexEntry> {
    html.lines().filter_map(parse_line).collect()
}

fn parse_line(line: &str) -> Option<IndexEntry> {
    let start = line.find("<a href=\"")? + "<a href=\"".len();
    let rest = line.get(start..)?;
    let end = rest.find('"')?;
    let href = rest.get(..end)?;
    if href.is_empty()
        || href.starts_with("..")
        || href.starts_with('/')
        || href.starts_with('?')
        || href.contains("://")
    {
        return None;
    }
    let is_dir = href.ends_with('/');
    let name = percent_decode(href.trim_end_matches('/'));
    let tail = rest
        .find("</a>")
        .and_then(|i| rest.get(i + "</a>".len()..))?;
    let mut fields = tail.split_whitespace();
    let published = match (fields.next(), fields.next()) {
        (Some(date), Some(time)) => Some(format!("{date} {time}")),
        _ => None,
    };
    let size = fields.next().and_then(|s| s.parse().ok());
    Some(IndexEntry {
        name,
        is_dir,
        published,
        size,
    })
}

/// Decodes `%XX` escapes; malformed escapes are kept literally.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&byte) = bytes.get(i) {
        if byte == b'%'
            && let Some(hex) = bytes.get(i + 1..i + 3)
            && let Ok(hex) = std::str::from_utf8(hex)
            && let Ok(decoded) = u8::from_str_radix(hex, 16)
        {
            out.push(decoded);
            i += 3;
            continue;
        }
        out.push(byte);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Extracts release series from the root listing: folders named `Blender<major>.<minor>`, newest first.
#[must_use]
pub fn series_from_index(entries: &[IndexEntry]) -> Vec<Series> {
    let mut series: Vec<Series> = entries
        .iter()
        .filter(|e| e.is_dir)
        .filter_map(|e| e.name.strip_prefix("Blender")?.parse().ok())
        .collect();
    series.sort_unstable_by(|a, b| b.cmp(a));
    series.dedup();
    series
}

/// Groups the archives of a series listing into releases, newest first.
///
/// `folder_url` is the absolute URL of the listing and must end with a slash.
#[must_use]
pub fn releases_from_index(entries: &[IndexEntry], folder_url: &str) -> Vec<Release> {
    let mut releases: BTreeMap<Version, Release> = BTreeMap::new();
    let new_release = |version| Release {
        version,
        artifacts: Vec::new(),
        checksum_url: None,
    };
    for entry in entries.iter().filter(|e| !e.is_dir) {
        let url = format!("{folder_url}{}", entry.name);
        if let Some(name) = parse_artifact_name(&entry.name) {
            releases
                .entry(name.version)
                .or_insert_with(|| new_release(name.version))
                .artifacts
                .push(Artifact {
                    file_name: entry.name.clone(),
                    url,
                    target: name.target,
                    format: name.format,
                    size: entry.size,
                    published: entry.published.clone(),
                });
        } else if let Some(version) = parse_checksum_name(&entry.name) {
            releases
                .entry(version)
                .or_insert_with(|| new_release(version))
                .checksum_url = Some(url);
        }
    }
    releases
        .into_values()
        .rev()
        .filter(|r| !r.artifacts.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kybos_core::{Arch, ArchiveFormat, Os, Target};

    const ROOT: &str = r#"<html>
<head><title>Index of /release/</title></head>
<body>
<h1>Index of /release/</h1><hr><pre><a href="../">../</a>
<a href="Blender2.79/">Blender2.79/</a>                                       29-Jul-2019 13:11                   -
<a href="Blender4.2/">Blender4.2/</a>                                        21-Jul-2026 07:22                   -
<a href="Blender5.3/">Blender5.3/</a>                                        08-Dec-2026 10:11                   -
<a href="BlenderBenchmark2.0/">BlenderBenchmark2.0/</a>                               01-Jan-2020 10:00                   -
<a href="GPL-license.txt">GPL-license.txt</a>                                    01-Jan-2010 10:00               17987
</pre><hr></body>
</html>"#;

    const SERIES: &str = r#"<pre><a href="../">../</a>
<a href="add-ons-legacy-bundle.zip">add-ons-legacy-bundle.zip</a>                          24-Jun-2024 12:15             3290995
<a href="blender-4.2.0-linux-x64.tar.xz">blender-4.2.0-linux-x64.tar.xz</a>                     16-Jul-2024 08:53           352269932
<a href="blender-4.2.0-macos-arm64.dmg">blender-4.2.0-macos-arm64.dmg</a>                      16-Jul-2024 08:53           308191094
<a href="blender-4.2.0-windows-x64.msi">blender-4.2.0-windows-x64.msi</a>                      16-Jul-2024 08:52           343519232
<a href="blender-4.2.0-windows-x64.zip">blender-4.2.0-windows-x64.zip</a>                      16-Jul-2024 08:53           383542405
<a href="blender-4.2.0.md5">blender-4.2.0.md5</a>                                  16-Jul-2024 08:53                 384
<a href="blender-4.2.0.sha256">blender-4.2.0.sha256</a>                               16-Jul-2024 08:53                 576
<a href="blender-4.2.10-windows-x64.zip">blender-4.2.10-windows-x64.zip</a>                     01-Jun-2025 08:53           383542999
</pre>"#;

    #[test]
    fn parses_entries() {
        let entries = parse_index(ROOT);
        assert_eq!(entries.len(), 5);
        assert_eq!(
            entries[1],
            IndexEntry {
                name: "Blender4.2".into(),
                is_dir: true,
                published: Some("21-Jul-2026 07:22".into()),
                size: None,
            }
        );
        assert_eq!(entries[4].size, Some(17987));
    }

    #[test]
    fn lists_series_newest_first() {
        let series = series_from_index(&parse_index(ROOT));
        assert_eq!(
            series,
            [Series::new(5, 3), Series::new(4, 2), Series::new(2, 79)]
        );
    }

    #[test]
    fn groups_releases() {
        let base = "https://download.blender.org/release/Blender4.2/";
        let releases = releases_from_index(&parse_index(SERIES), base);
        assert_eq!(releases.len(), 2);
        assert_eq!(releases[0].version, Version::new(4, 2, 10));
        assert!(releases[0].checksum_url.is_none());

        let first = &releases[1];
        assert_eq!(first.version, Version::new(4, 2, 0));
        assert_eq!(first.artifacts.len(), 3);
        assert_eq!(
            first.checksum_url.as_deref(),
            Some("https://download.blender.org/release/Blender4.2/blender-4.2.0.sha256")
        );
        let windows = first
            .artifact_for(Target {
                os: Os::Windows,
                arch: Arch::X64,
            })
            .unwrap();
        assert_eq!(windows.format, ArchiveFormat::Zip);
        assert_eq!(windows.size, Some(383_542_405));
        assert!(
            windows
                .url
                .ends_with("/Blender4.2/blender-4.2.0-windows-x64.zip")
        );
    }

    #[test]
    fn decodes_percent_escapes() {
        assert_eq!(percent_decode("a%20b"), "a b");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz"), "%zz");
    }
}
