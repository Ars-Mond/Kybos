//! The `manifest.json` document of a profile.

use std::collections::BTreeMap;

use kybos_core::{Os, Series};
use serde::{Deserialize, Serialize};

use crate::category::Category;

/// Value of [`Manifest::format`] that identifies a Kybos profile.
pub const FORMAT: &str = "kybos-profile";

/// Manifest schema version written by this crate. Readers accept this version and older ones.
pub const SCHEMA: u32 = 1;

/// Where a profile was exported from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    /// Version of the build the profile was taken from, e.g. `4.2.3`.
    pub blender_version: Option<String>,
    /// Series of that build.
    pub series: Option<Series>,
    /// Operating system of the exporting machine.
    pub os: Os,
}

/// A file stored in the profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Category the file belongs to.
    pub category: Category,
    /// Path relative to the Blender user folder, with `/` separators.
    pub path: String,
    /// Size in bytes.
    pub size: u64,
    /// Lowercase hexadecimal SHA-256 of the content.
    pub sha256: String,
}

/// The manifest of a profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    /// Always [`FORMAT`].
    pub format: String,
    /// Schema version, see [`SCHEMA`].
    pub schema: u32,
    /// Export time as a Unix timestamp.
    pub created_at: u64,
    /// Program that wrote the profile, e.g. `Kybos 0.1.0`.
    pub generator: String,
    /// Where the profile was exported from.
    pub source: Source,
    /// Whether `launcher.json` is present.
    #[serde(default)]
    pub launcher: bool,
    /// Stored files.
    pub entries: Vec<Entry>,
}

/// File count and total size of one category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CategorySummary {
    /// The category.
    pub category: Category,
    /// Number of files.
    pub files: usize,
    /// Total size in bytes.
    pub bytes: u64,
}

impl Manifest {
    /// Per-category totals in [`Category::ALL`] order, including the launcher settings when present.
    #[must_use]
    pub fn summary(&self) -> Vec<CategorySummary> {
        summarize(
            self.entries.iter().map(|e| (e.category, e.size)),
            self.launcher,
        )
    }
}

/// Groups `(category, size)` pairs into summaries in display order.
pub(crate) fn summarize(
    items: impl Iterator<Item = (Category, u64)>,
    launcher: bool,
) -> Vec<CategorySummary> {
    let mut totals: BTreeMap<Category, (usize, u64)> = BTreeMap::new();
    for (category, size) in items {
        let total = totals.entry(category).or_default();
        total.0 += 1;
        total.1 = total.1.saturating_add(size);
    }
    if launcher {
        totals.entry(Category::Launcher).or_insert((1, 0));
    }
    Category::ALL
        .iter()
        .filter_map(|category| {
            let (files, bytes) = *totals.get(category)?;
            Some(CategorySummary {
                category: *category,
                files,
                bytes,
            })
        })
        .collect()
}
