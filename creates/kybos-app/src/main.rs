//! Kybos: a tray-resident launcher and version manager for Blender.
//!
//! Without arguments the launcher window opens, or comes to the front if Kybos already runs. `--background` starts in the tray, `open <files>` opens `.blend` files with the preferred build and `launch <build>` starts a build; both exit right after starting Blender.

// Release builds are GUI applications on Windows: no console window opens with them.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod cli;
mod format;
mod i18n;
mod icon;
mod logger;
mod notices;
mod services;
mod state;
mod tray;

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc;

use anyhow::{Context as _, Result, anyhow};
use kybos_core::store::load_json_or_default;
use kybos_core::{AppDirs, BuildId, InstalledBuild, Library, Settings};
use kybos_platform::instance::{self, Instance, InstanceMessage};

use crate::cli::Command;
use crate::services::{Event, Waker};

fn main() -> ExitCode {
    let command = match cli::parse(std::env::args_os().skip(1)) {
        Ok(command) => command,
        Err(err) => {
            eprintln!("kybos: {err:#}\n\n{}", cli::USAGE);
            return ExitCode::from(2);
        }
    };
    match run(command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            log::error!("{err:#}");
            eprintln!("kybos: {err:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(command: Command) -> Result<()> {
    match command {
        Command::Help => {
            println!("{}", cli::USAGE);
            Ok(())
        }
        Command::Version => {
            println!("kybos {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Command::Open { files } => launch_detached(&prepare()?, None, &files),
        Command::Launch { build, files } => {
            launch_detached(&prepare()?, Some(&BuildId(build)), &files)
        }
        Command::Run { background } => run_window(prepare()?, background),
    }
}

/// Environment variable that keeps all Kybos data under one folder instead of the per-user locations.
const HOME_VAR: &str = "KYBOS_HOME";

/// Locates the user folders, creates them and starts logging.
fn prepare() -> Result<AppDirs> {
    let dirs = match std::env::var_os(HOME_VAR) {
        Some(root) if !root.is_empty() => AppDirs::under(root),
        _ => AppDirs::discover().context("cannot locate the user folders")?,
    };
    for dir in [&dirs.config, &dirs.data, &dirs.cache] {
        fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    logger::init(&dirs.log_file());
    Ok(dirs)
}

/// Starts a build with `files` and returns. Errors are also shown in a message box, because this path usually runs from the file manager without a console.
fn launch_detached(dirs: &AppDirs, explicit: Option<&BuildId>, files: &[PathBuf]) -> Result<()> {
    let settings: Settings = load_json_or_default(&dirs.settings_file());
    let library: Library = load_json_or_default(&dirs.library_file());
    let t = i18n::strings(settings.language);
    let result = pick_build(&library, explicit, settings.preferred_build.as_ref())
        .ok_or_else(|| anyhow!(t.error_no_builds))
        .and_then(|build| {
            let options = build.launch.as_ref().unwrap_or(&settings.default_launch);
            let pid = kybos_core::launch::launch(build, options, files)?;
            log::info!(
                "opened {} file(s) with {} (pid {pid})",
                files.len(),
                build.display_name()
            );
            Ok(())
        });
    if let Err(err) = &result {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title(t.open_failed_title)
            .set_description(format!("{err:#}"))
            .show();
    }
    result
}

/// Chooses the build to start: the explicit one, else the preferred one, else the newest present build.
///
/// An explicit identifier that is not in the library selects nothing, so a typo does not start a different build.
fn pick_build<'a>(
    library: &'a Library,
    explicit: Option<&BuildId>,
    preferred: Option<&BuildId>,
) -> Option<&'a InstalledBuild> {
    if let Some(id) = explicit {
        return library.get(id).filter(|b| b.is_present());
    }
    preferred
        .and_then(|id| library.get(id))
        .filter(|b| b.is_present())
        .or_else(|| library.sorted().into_iter().find(|b| b.is_present()))
}

/// Runs the launcher window, or brings the running instance to the front.
fn run_window(dirs: AppDirs, background: bool) -> Result<()> {
    let primary = match instance::acquire(&dirs.data).context("cannot check for a running Kybos")? {
        Instance::Primary(primary) => primary,
        Instance::Secondary => {
            if !background {
                instance::notify_primary(&dirs.data, InstanceMessage::Show)
                    .context("cannot reach the running Kybos")?;
            }
            return Ok(());
        }
    };
    let (tx, rx) = mpsc::channel();
    let waker = Waker::default();
    {
        let tx = tx.clone();
        let waker = waker.clone();
        primary
            .listen(move |message| {
                let _ = tx.send(Event::Instance(message));
                waker.wake();
            })
            .context("cannot listen for other Kybos processes")?;
    }
    log::info!(
        "Kybos {} started{}",
        env!("CARGO_PKG_VERSION"),
        if background { " in the background" } else { "" }
    );
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Kybos")
            .with_app_id("kybos")
            .with_inner_size([1180.0, 780.0])
            .with_min_inner_size([900.0, 580.0])
            .with_visible(!background)
            .with_icon(icon::window_icon()),
        centered: true,
        persist_window: true,
        ..Default::default()
    };
    eframe::run_native(
        "Kybos",
        options,
        Box::new(move |cc| {
            kybos_ui::install(&cc.egui_ctx);
            waker.set(cc.egui_ctx.clone());
            Ok(Box::new(app::KybosApp::new(
                &cc.egui_ctx,
                dirs,
                tx,
                rx,
                waker,
            )))
        }),
    )
    .map_err(|err| anyhow!("the window could not be created: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_explicit_build_selects_nothing() {
        let library = Library::default();
        assert!(pick_build(&library, Some(&BuildId("nope".to_owned())), None).is_none());
        assert!(pick_build(&library, None, None).is_none());
    }
}
