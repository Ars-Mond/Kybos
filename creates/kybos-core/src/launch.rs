//! Launch options and starting Blender processes.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use crate::error::CoreError;
use crate::library::InstalledBuild;
use crate::release::Os;

/// Graphics backend requested with `--gpu-backend`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GpuBackend {
    /// Let Blender choose.
    #[default]
    Auto,
    /// OpenGL.
    OpenGl,
    /// Vulkan, available since Blender 4.2.
    Vulkan,
    /// Metal, the only backend on macOS.
    Metal,
}

impl GpuBackend {
    /// Every backend, in the order shown in the interface.
    pub const ALL: [Self; 4] = [Self::Auto, Self::OpenGl, Self::Vulkan, Self::Metal];

    /// Value passed to `--gpu-backend`, or `None` for [`GpuBackend::Auto`].
    #[must_use]
    pub const fn argument(self) -> Option<&'static str> {
        match self {
            Self::Auto => None,
            Self::OpenGl => Some("opengl"),
            Self::Vulkan => Some("vulkan"),
            Self::Metal => Some("metal"),
        }
    }
}

/// An environment variable set for the Blender process.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvVar {
    /// Variable name.
    pub key: String,
    /// Variable value.
    pub value: String,
    /// Disabled variables are kept in the list but not passed on.
    #[serde(default = "enabled_default")]
    pub enabled: bool,
}

const fn enabled_default() -> bool {
    true
}

/// Parameters used when starting a build.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LaunchOptions {
    /// Pass `--factory-startup`: ignore the user's startup file and preferences.
    pub factory_startup: bool,
    /// Keep a console window with Blender's output (Windows only).
    pub show_console: bool,
    /// Pass `--debug`.
    pub debug: bool,
    /// Graphics backend.
    pub gpu_backend: GpuBackend,
    /// Application template to start with (`--app-template`); empty for none.
    pub app_template: String,
    /// Python script to run after loading (`--python`); empty for none.
    pub python_script: String,
    /// Further arguments, split like a shell command line.
    pub extra_args: String,
    /// Environment variables for the process.
    pub env: Vec<EnvVar>,
}

impl LaunchOptions {
    /// Builds the argument list for opening `files`.
    ///
    /// Startup flags come first because Blender applies them before loading a file; `--python` comes after the files so the script sees the loaded data.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::UnclosedQuote`] if [`LaunchOptions::extra_args`] has an unclosed quote.
    pub fn arguments(&self, files: &[PathBuf]) -> Result<Vec<String>, CoreError> {
        let mut args = Vec::new();
        if self.factory_startup {
            args.push("--factory-startup".to_owned());
        }
        if self.debug {
            args.push("--debug".to_owned());
        }
        if let Some(backend) = self.gpu_backend.argument() {
            args.push("--gpu-backend".to_owned());
            args.push(backend.to_owned());
        }
        if !self.app_template.trim().is_empty() {
            args.push("--app-template".to_owned());
            args.push(self.app_template.trim().to_owned());
        }
        args.extend(split_args(&self.extra_args)?);
        args.extend(files.iter().map(|f| f.to_string_lossy().into_owned()));
        if !self.python_script.trim().is_empty() {
            args.push("--python".to_owned());
            args.push(self.python_script.trim().to_owned());
        }
        Ok(args)
    }
}

/// Splits a command line into arguments.
///
/// Whitespace separates arguments; single or double quotes group them. Inside double quotes `\"` stands for a quote and `\\` for a backslash; every other backslash is literal, so Windows paths need no escaping.
///
/// # Errors
///
/// Returns [`CoreError::UnclosedQuote`] if a quote is not closed.
pub fn split_args(line: &str) -> Result<Vec<String>, CoreError> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_arg = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => {
                if in_arg {
                    args.push(std::mem::take(&mut current));
                    in_arg = false;
                }
            }
            '\'' => {
                in_arg = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(c) => current.push(c),
                        None => return Err(CoreError::UnclosedQuote),
                    }
                }
            }
            '"' => {
                in_arg = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') if matches!(chars.peek(), Some('"' | '\\')) => {
                            if let Some(escaped) = chars.next() {
                                current.push(escaped);
                            }
                        }
                        Some(c) => current.push(c),
                        None => return Err(CoreError::UnclosedQuote),
                    }
                }
            }
            c => {
                in_arg = true;
                current.push(c);
            }
        }
    }
    if in_arg {
        args.push(current);
    }
    Ok(args)
}

/// Windows process creation flag that opens a new console for a console program.
#[cfg(windows)]
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
/// Windows process creation flag that starts a console program without a window.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Prepares the command that starts `build` with `options`, opening `files`.
///
/// On Windows, a build started without a console uses `blender-launcher.exe` when the build has it, and otherwise `blender.exe` with no window.
///
/// # Errors
///
/// Returns [`CoreError::ExecutableMissing`] if the build's executable is gone and [`CoreError::UnclosedQuote`] if the extra arguments are malformed.
pub fn command(
    build: &InstalledBuild,
    options: &LaunchOptions,
    files: &[PathBuf],
) -> Result<Command, CoreError> {
    let executable = build.executable();
    if !executable.is_file() {
        return Err(CoreError::ExecutableMissing(build.path.clone()));
    }
    let program = match build.gui_launcher() {
        Some(launcher) if !options.show_console => launcher,
        _ => executable,
    };
    let mut cmd = Command::new(&program);
    cmd.args(options.arguments(files)?);
    for var in options
        .env
        .iter()
        .filter(|v| v.enabled && !v.key.trim().is_empty())
    {
        cmd.env(var.key.trim(), &var.value);
    }
    let working_dir = files
        .first()
        .and_then(|f| f.parent())
        .filter(|p| p.is_dir())
        .unwrap_or(&build.path);
    cmd.current_dir(working_dir);
    cmd.stdin(Stdio::null());
    if build.target.os != Os::Windows || !options.show_console {
        cmd.stdout(Stdio::null()).stderr(Stdio::null());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        let is_launcher = program
            .file_name()
            .is_some_and(|n| n == "blender-launcher.exe");
        let flags = if options.show_console {
            CREATE_NEW_CONSOLE
        } else if is_launcher {
            0
        } else {
            CREATE_NO_WINDOW
        };
        cmd.creation_flags(flags);
    }
    Ok(cmd)
}

/// Starts `build` and returns the process ID.
///
/// The process is not tied to the launcher: closing Kybos leaves Blender running. A background thread waits for the process so it does not linger as a zombie on Unix.
///
/// # Errors
///
/// Returns the errors of [`command`], and [`CoreError::Spawn`] if the operating system refuses to start the program.
pub fn launch(
    build: &InstalledBuild,
    options: &LaunchOptions,
    files: &[PathBuf],
) -> Result<u32, CoreError> {
    let mut cmd = command(build, options, files)?;
    let program = Path::new(cmd.get_program()).to_owned();
    let mut child = cmd
        .spawn()
        .map_err(|source| CoreError::Spawn { program, source })?;
    let pid = child.id();
    log::info!("started {} as process {pid}", build.display_name());
    let spawned = std::thread::Builder::new()
        .name(format!("reap-{pid}"))
        .spawn(move || {
            let _ = child.wait();
        });
    if let Err(err) = spawned {
        log::warn!("cannot watch process {pid}: {err}");
    }
    Ok(pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_plain_and_quoted_arguments() {
        assert_eq!(split_args("").unwrap(), Vec::<String>::new());
        assert_eq!(split_args("  -a   b ").unwrap(), ["-a", "b"]);
        assert_eq!(
            split_args(r#"--python "C:\My Scripts\a.py" -x"#).unwrap(),
            ["--python", r"C:\My Scripts\a.py", "-x"]
        );
        assert_eq!(split_args("'a b' c").unwrap(), ["a b", "c"]);
        assert_eq!(split_args(r#""say \"hi\"""#).unwrap(), [r#"say "hi""#]);
        assert_eq!(split_args(r"C:\path\to").unwrap(), [r"C:\path\to"]);
        assert_eq!(split_args(r#"pre"fix"post"#).unwrap(), ["prefixpost"]);
        assert_eq!(split_args(r#""""#).unwrap(), [""]);
    }

    #[test]
    fn unclosed_quotes_are_errors() {
        assert!(matches!(split_args("\"abc"), Err(CoreError::UnclosedQuote)));
        assert!(matches!(split_args("'abc"), Err(CoreError::UnclosedQuote)));
    }

    #[test]
    fn argument_order() {
        let options = LaunchOptions {
            factory_startup: true,
            debug: true,
            gpu_backend: GpuBackend::Vulkan,
            app_template: "Video_Editing".into(),
            python_script: "init.py".into(),
            extra_args: "--threads 4".into(),
            ..LaunchOptions::default()
        };
        let args = options.arguments(&[PathBuf::from("scene.blend")]).unwrap();
        assert_eq!(
            args,
            [
                "--factory-startup",
                "--debug",
                "--gpu-backend",
                "vulkan",
                "--app-template",
                "Video_Editing",
                "--threads",
                "4",
                "scene.blend",
                "--python",
                "init.py"
            ]
        );
        assert!(LaunchOptions::default().arguments(&[]).unwrap().is_empty());
    }
}
