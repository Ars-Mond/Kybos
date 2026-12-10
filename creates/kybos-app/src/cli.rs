//! Command line of the `kybos` executable.

use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::{Result, bail};

/// Help text printed by `kybos --help`.
pub(crate) const USAGE: &str = "\
Usage:
  kybos                         Open the launcher window
  kybos --background            Start in the tray without opening the window
  kybos open <file>...          Open .blend files with the preferred build
  kybos launch <build> [file]...  Start an installed build by its identifier
  kybos --help | --version

Set KYBOS_HOME to keep settings, the library list and logs in one folder.";

/// What the process was asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Command {
    /// Run the launcher; `background` keeps the window hidden.
    Run { background: bool },
    /// Open files with the preferred build and exit.
    Open { files: Vec<PathBuf> },
    /// Start a specific build, optionally with files, and exit.
    Launch { build: String, files: Vec<PathBuf> },
    /// Print usage.
    Help,
    /// Print the version.
    Version,
}

/// Parses the arguments that follow the program name.
///
/// A lone path that is not a subcommand is treated as `open <path>`, so the executable can be picked in the system's "Open with" dialog.
///
/// # Errors
///
/// Returns an error for unknown options, a missing build identifier or `open` without files.
pub(crate) fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Command> {
    let mut args = args.into_iter();
    let Some(first) = args.next() else {
        return Ok(Command::Run { background: false });
    };
    let rest: Vec<OsString> = args.collect();
    match first.to_str() {
        Some("--background") => {
            reject_extra(&rest)?;
            Ok(Command::Run { background: true })
        }
        Some("-h" | "--help" | "help") => Ok(Command::Help),
        Some("-V" | "--version") => Ok(Command::Version),
        Some("open") => {
            if rest.is_empty() {
                bail!("`open` needs at least one file");
            }
            Ok(Command::Open {
                files: rest.into_iter().map(PathBuf::from).collect(),
            })
        }
        Some("launch") => {
            let mut rest = rest.into_iter();
            let Some(build) = rest.next() else {
                bail!("`launch` needs a build identifier");
            };
            let Some(build) = build.to_str().map(str::to_owned) else {
                bail!("the build identifier is not valid Unicode");
            };
            Ok(Command::Launch {
                build,
                files: rest.map(PathBuf::from).collect(),
            })
        }
        Some(option) if option.starts_with('-') => bail!("unknown option `{option}`"),
        _ => {
            let mut files = vec![PathBuf::from(first)];
            files.extend(rest.into_iter().map(PathBuf::from));
            Ok(Command::Open { files })
        }
    }
}

fn reject_extra(rest: &[OsString]) -> Result<()> {
    match rest.first() {
        Some(extra) => bail!("unexpected argument `{}`", extra.to_string_lossy()),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_strs(args: &[&str]) -> Result<Command> {
        parse(args.iter().map(OsString::from))
    }

    #[test]
    fn no_arguments_open_the_window() {
        assert_eq!(parse_strs(&[]).unwrap(), Command::Run { background: false });
        assert_eq!(
            parse_strs(&["--background"]).unwrap(),
            Command::Run { background: true }
        );
    }

    #[test]
    fn open_and_launch_collect_files() {
        assert_eq!(
            parse_strs(&["open", "a.blend", "b.blend"]).unwrap(),
            Command::Open {
                files: vec![PathBuf::from("a.blend"), PathBuf::from("b.blend")]
            }
        );
        assert_eq!(
            parse_strs(&["launch", "4.2.3-windows-x64", "c.blend"]).unwrap(),
            Command::Launch {
                build: "4.2.3-windows-x64".to_owned(),
                files: vec![PathBuf::from("c.blend")]
            }
        );
    }

    #[test]
    fn a_bare_path_is_opened() {
        assert_eq!(
            parse_strs(&["scene.blend"]).unwrap(),
            Command::Open {
                files: vec![PathBuf::from("scene.blend")]
            }
        );
    }

    #[test]
    fn invalid_input_is_rejected() {
        assert!(parse_strs(&["open"]).is_err());
        assert!(parse_strs(&["launch"]).is_err());
        assert!(parse_strs(&["--frobnicate"]).is_err());
        assert!(parse_strs(&["--background", "extra"]).is_err());
    }
}
