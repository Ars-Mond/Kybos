//! Metadata of extensions: the `blender_manifest.toml` next to their `__init__.py`.

use std::fs;
use std::path::Path;

use serde::Deserialize;

/// File name of an extension manifest.
pub(crate) const MANIFEST_FILE: &str = "blender_manifest.toml";

/// Fields of an extension manifest that Kybos shows.
///
/// Blender requires `name`, `version`, `maintainer` and `blender_version_min`; this reader accepts manifests with missing fields so that a damaged extension still appears in the list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub(crate) struct Manifest {
    pub name: Option<String>,
    pub version: Option<String>,
    pub maintainer: Option<String>,
    pub tagline: Option<String>,
    /// `add-on` or `theme`.
    #[serde(rename = "type")]
    pub kind: Option<String>,
}

impl Manifest {
    /// Returns `true` for themes, which live in the same repositories as add-ons.
    pub(crate) fn is_theme(&self) -> bool {
        self.kind.as_deref() == Some("theme")
    }
}

/// Reads a manifest; `None` when the file is missing or invalid, as Blender then skips the extension.
pub(crate) fn read_manifest(path: &Path) -> Option<Manifest> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) => {
            log::debug!("cannot read {}: {err}", path.display());
            return None;
        }
    };
    match parse_manifest(&text) {
        Ok(manifest) => Some(manifest),
        Err(err) => {
            log::debug!("invalid {}: {err}", path.display());
            None
        }
    }
}

fn parse_manifest(text: &str) -> Result<Manifest, toml::de::Error> {
    toml::from_str(text.strip_prefix('\u{feff}').unwrap_or(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_fields_kybos_shows() {
        let text = r#"
schema_version = "1.0.0"
id = "node_wrangler"
version = "3.54.0"
name = "Node Wrangler"
tagline = "Tools to enhance and speed up node-based workflow"
maintainer = "Community <community@example.org>"
type = "add-on"
tags = ["Node"]
blender_version_min = "4.2.0"
license = ["SPDX:GPL-3.0-or-later"]

[permissions]
files = "Import images"
"#;
        let manifest = parse_manifest(text).unwrap();
        assert_eq!(manifest.name.as_deref(), Some("Node Wrangler"));
        assert_eq!(manifest.version.as_deref(), Some("3.54.0"));
        assert_eq!(
            manifest.maintainer.as_deref(),
            Some("Community <community@example.org>")
        );
        assert_eq!(
            manifest.tagline.as_deref(),
            Some("Tools to enhance and speed up node-based workflow")
        );
        assert!(!manifest.is_theme());
    }

    #[test]
    fn themes_and_partial_manifests() {
        let theme = parse_manifest("\u{feff}name = \"Dark\"\ntype = \"theme\"\n").unwrap();
        assert!(theme.is_theme());
        assert_eq!(parse_manifest("").unwrap(), Manifest::default());
        assert!(parse_manifest("name = 5").is_err());
        assert!(parse_manifest("name = \"unterminated").is_err());
    }

    #[test]
    fn a_missing_manifest_reads_as_none() {
        assert_eq!(
            read_manifest(Path::new("no/such/blender_manifest.toml")),
            None
        );
    }
}
