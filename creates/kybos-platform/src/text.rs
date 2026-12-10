//! Escaping for the configuration formats written by this crate, and small helpers shared by them.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::error::PlatformError;

/// Quotes one argument of the `Exec` key of a freedesktop.org desktop entry.
///
/// The specification applies the string escape rules before the quoting rules, so a literal backslash becomes four backslashes and `$`, `` ` `` and `"` get an escaped backslash. A `%` is doubled because `Exec` reserves it for field codes.
#[cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by Linux integration and tests")
)]
pub(crate) fn desktop_exec_quote(arg: &str) -> String {
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    for c in arg.chars() {
        match c {
            '\\' => out.push_str(r"\\\\"),
            '"' | '`' | '$' => {
                out.push_str(r"\\");
                out.push(c);
            }
            '%' => out.push_str("%%"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Escapes text for XML character data and attribute values.
#[cfg_attr(
    not(target_os = "macos"),
    allow(dead_code, reason = "used by macOS integration and tests")
)]
pub(crate) fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

/// The user's home directory.
pub(crate) fn home_dir() -> Result<PathBuf, PlatformError> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .ok_or(PlatformError::NoHomeDir)
}

/// An XDG base directory: the variable if it holds an absolute path, else `fallback` below the home directory.
#[cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by Linux integration only")
)]
pub(crate) fn xdg_dir(var: &str, fallback: &str) -> Result<PathBuf, PlatformError> {
    match env::var_os(var).map(PathBuf::from) {
        Some(path) if path.is_absolute() => Ok(path),
        _ => Ok(home_dir()?.join(fallback)),
    }
}

/// Writes a text file, creating its folder.
#[cfg_attr(
    windows,
    allow(dead_code, reason = "used by macOS and Linux integration")
)]
pub(crate) fn write_file(path: &Path, contents: &str) -> Result<(), PlatformError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| PlatformError::io("create directory", parent, e))?;
    }
    fs::write(path, contents).map_err(|e| PlatformError::io("write", path, e))
}

/// Deletes a file; a missing file is not an error.
#[cfg_attr(
    windows,
    allow(dead_code, reason = "used by macOS and Linux integration")
)]
pub(crate) fn remove_file(path: &Path) -> Result<(), PlatformError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(PlatformError::io("delete", path, e)),
    }
}

/// Runs a tool to completion and returns its standard output.
pub(crate) fn run(program: &str, args: &[&str]) -> Result<String, PlatformError> {
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| PlatformError::Command {
            program: program.to_owned(),
            message: e.to_string(),
        })?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(PlatformError::Command {
            program: program.to_owned(),
            message: format!(
                "{}: {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_desktop_exec_arguments() {
        assert_eq!(desktop_exec_quote("/opt/kybos"), r#""/opt/kybos""#);
        assert_eq!(desktop_exec_quote(r"a\b"), r#""a\\\\b""#);
        assert_eq!(desktop_exec_quote("$HOME"), r#""\\$HOME""#);
        assert_eq!(desktop_exec_quote(r#"say "x""#), r#""say \\"x\\"""#);
        assert_eq!(desktop_exec_quote("100%"), r#""100%%""#);
    }

    #[test]
    fn escapes_xml() {
        assert_eq!(xml_escape(r#"a<b>&"c'"#), "a&lt;b&gt;&amp;&quot;c&apos;");
    }
}
