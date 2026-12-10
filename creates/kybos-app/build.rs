//! Build script of the Kybos executable: puts the third-party notices that the release workflow generates into `OUT_DIR`, where the About section embeds them.

use std::env;
use std::fs;
use std::path::PathBuf;

/// Copies the file that `KYBOS_NOTICES` names to `OUT_DIR/third-party-notices.md`; without the variable, as in local builds, the copy is empty.
///
/// # Panics
///
/// Panics if the named file cannot be read or the copy cannot be written, so that a release build never goes out without its notices.
fn main() {
    println!("cargo::rerun-if-env-changed=KYBOS_NOTICES");
    let text = match env::var_os("KYBOS_NOTICES").filter(|path| !path.is_empty()) {
        Some(path) => {
            let path = PathBuf::from(path);
            println!("cargo::rerun-if-changed={}", path.display());
            fs::read_to_string(&path)
                .unwrap_or_else(|err| panic!("cannot read the notices {}: {err}", path.display()))
        }
        None => String::new(),
    };
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"))
        .join("third-party-notices.md");
    fs::write(&out, text).unwrap_or_else(|err| panic!("cannot write {}: {err}", out.display()));
}
