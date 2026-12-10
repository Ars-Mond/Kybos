//! JSON files on disk.

use std::fs;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::CoreError;

/// Loads a JSON document, returning `T::default()` if the file does not exist.
///
/// # Errors
///
/// Returns [`CoreError::Io`] if the file exists but cannot be read, and [`CoreError::Json`] if it does not hold a valid `T`.
pub fn load_json<T: DeserializeOwned + Default>(path: &Path) -> Result<T, CoreError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(T::default()),
        Err(err) => return Err(CoreError::io("read", path, err)),
    };
    serde_json::from_str(&text).map_err(|source| CoreError::Json {
        path: path.to_owned(),
        source,
    })
}

/// Loads a JSON document and falls back to `T::default()` if it is missing or damaged.
///
/// A damaged file is renamed to `<name>.corrupt` so the user can recover it, and the reason is logged.
#[must_use]
pub fn load_json_or_default<T: DeserializeOwned + Default>(path: &Path) -> T {
    match load_json(path) {
        Ok(value) => value,
        Err(err) => {
            log::error!("{err}; starting with defaults");
            if matches!(err, CoreError::Json { .. }) {
                let mut backup = path.as_os_str().to_owned();
                backup.push(".corrupt");
                if let Err(rename_err) = fs::rename(path, PathBuf::from(backup)) {
                    log::warn!(
                        "cannot keep the damaged file {}: {rename_err}",
                        path.display()
                    );
                }
            }
            T::default()
        }
    }
}

/// Writes a JSON document atomically: to a temporary file next to `path`, then renamed over it.
///
/// # Errors
///
/// Returns [`CoreError::Io`] if the directory cannot be created or the file cannot be written, and [`CoreError::Json`] if `value` cannot be serialized.
pub fn save_json<T: Serialize>(path: &Path, value: &T) -> Result<(), CoreError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| CoreError::io("create directory", parent, e))?;
    }
    let json = serde_json::to_vec_pretty(value).map_err(|source| CoreError::Json {
        path: path.to_owned(),
        source,
    })?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let mut file = fs::File::create(&tmp).map_err(|e| CoreError::io("create", &tmp, e))?;
    file.write_all(&json)
        .and_then(|()| file.sync_all())
        .map_err(|e| CoreError::io("write", &tmp, e))?;
    drop(file);
    fs::rename(&tmp, path).map_err(|e| CoreError::io("replace", path, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Doc {
        value: u32,
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kybos-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn missing_file_is_default() {
        let dir = temp_dir("missing");
        let doc: Doc = load_json(&dir.join("none.json")).unwrap();
        assert_eq!(doc, Doc::default());
    }

    #[test]
    fn roundtrip() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("nested").join("doc.json");
        save_json(&path, &Doc { value: 7 }).unwrap();
        assert_eq!(load_json::<Doc>(&path).unwrap(), Doc { value: 7 });
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn damaged_file_is_set_aside() {
        let dir = temp_dir("damaged");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("doc.json");
        fs::write(&path, "{ not json").unwrap();
        assert!(load_json::<Doc>(&path).is_err());
        assert_eq!(load_json_or_default::<Doc>(&path), Doc::default());
        assert!(dir.join("doc.json.corrupt").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
