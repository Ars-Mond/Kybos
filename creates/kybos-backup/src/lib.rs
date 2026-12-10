//! Kybos profile archives.
//!
//! A profile is a zip file that carries a Blender user configuration from one build, machine or operating system to another. Blender's own import only copies preferences between neighbouring versions; a profile can be applied to any build and holds exactly the parts the user picked.
//!
//! ```text
//! manifest.json      format id, schema version, source, and every file with its category, size and SHA-256
//! launcher.json      optional Kybos settings: launch options, favourites, preferred build
//! files/<path>       files relative to the Blender user folder, e.g. files/config/userpref.blend
//! ```
//!
//! Export: [`plan_export`] collects the files of the chosen [`Category`] values and [`write_archive`] packs them. Import: [`open_archive`] validates the manifest and every path, and [`import_archive`] verifies each file's checksum before it replaces anything, optionally saving the files it replaces into a backup profile first.

mod archive;
mod category;
mod error;
mod manifest;

pub use archive::{
    Conflict, ExportPlan, ImportOptions, ImportReport, PlannedFile, ProfileArchive, import_archive,
    open_archive, plan_export, write_archive,
};
pub use category::Category;
pub use error::BackupError;
pub use manifest::{CategorySummary, Entry, FORMAT, Manifest, SCHEMA, Source};
