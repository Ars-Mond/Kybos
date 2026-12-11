//! The notification-area icon and its menu.
//!
//! The app describes the menu as a [`TrayModel`]; [`Tray::update`] rebuilds the native menu when the model changes. On Linux the icon lives on a GTK thread, because AppIndicator needs a running GTK main loop; elsewhere it lives on the window's thread.

use std::sync::Arc;
use std::sync::mpsc::Sender;

use kybos_core::BuildId;
use tray_icon::menu::{MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};

use crate::services::{Event, Waker};

const SHOW_ID: &str = "show";
const CHECK_ID: &str = "check";
const CHECK_APP_ID: &str = "check-app";
const DOWNLOAD_APP_ID: &str = "download-app";
const QUIT_ID: &str = "quit";
const FAVORITE_PREFIX: &str = "fav:";
const LAUNCH_PREFIX: &str = "launch:";

/// What a tray interaction asks the app to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TrayCommand {
    /// Show and focus the window.
    Show,
    /// Start a build.
    Launch(BuildId),
    /// Check for patch releases of the installed Blender series now.
    CheckUpdates,
    /// Check for a newer Kybos now.
    CheckAppRelease,
    /// Open the page of the newer Kybos release.
    OpenAppRelease,
    /// Quit Kybos.
    Quit,
}

/// A build entry of the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TrayBuild {
    pub id: BuildId,
    pub label: String,
}

/// Contents of the tray menu, already translated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TrayModel {
    pub open: String,
    pub favorites_title: String,
    pub favorites: Vec<TrayBuild>,
    pub installed_title: String,
    pub installed: Vec<TrayBuild>,
    pub running: String,
    pub check: String,
    pub check_app: String,
    /// Entry that opens the newer Kybos release, shown once one is found.
    pub download_app: Option<String>,
    pub quit: String,
    pub tooltip: String,
}

/// Maps a menu item identifier to a command.
pub(crate) fn command_for(id: &str) -> Option<TrayCommand> {
    match id {
        SHOW_ID => Some(TrayCommand::Show),
        CHECK_ID => Some(TrayCommand::CheckUpdates),
        CHECK_APP_ID => Some(TrayCommand::CheckAppRelease),
        DOWNLOAD_APP_ID => Some(TrayCommand::OpenAppRelease),
        QUIT_ID => Some(TrayCommand::Quit),
        _ => id
            .strip_prefix(FAVORITE_PREFIX)
            .or_else(|| id.strip_prefix(LAUNCH_PREFIX))
            .filter(|build| !build.is_empty())
            .map(|build| TrayCommand::Launch(BuildId(build.to_owned()))),
    }
}

/// Routes menu and icon events to the app. Call once, before the icon is created.
pub(crate) fn install_handlers(tx: Sender<Event>, waker: Waker) {
    let menu_tx = tx.clone();
    let menu_waker = waker.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        if let Some(command) = command_for(&event.id.0) {
            let _ = menu_tx.send(Event::Tray(command));
            menu_waker.wake();
        }
    })));
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        let show = matches!(
            event,
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } | TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            }
        );
        if show {
            let _ = tx.send(Event::Tray(TrayCommand::Show));
            waker.wake();
        }
    }));
}

/// Escapes `&`, which menus treat as a mnemonic marker.
fn menu_text(text: &str) -> String {
    text.replace('&', "&&")
}

/// Replaces the items of `menu` with the entries of `model`.
fn fill(menu: &tray_icon::menu::Menu, model: &TrayModel) -> tray_icon::menu::Result<()> {
    while menu.remove_at(0).is_some() {}
    menu.append(&MenuItem::with_id(
        SHOW_ID,
        menu_text(&model.open),
        true,
        None,
    ))?;
    menu.append(&PredefinedMenuItem::separator())?;
    if !model.favorites.is_empty() {
        menu.append(&MenuItem::new(
            menu_text(&model.favorites_title),
            false,
            None,
        ))?;
        for build in &model.favorites {
            menu.append(&MenuItem::with_id(
                format!("{FAVORITE_PREFIX}{}", build.id.0),
                menu_text(&build.label),
                true,
                None,
            ))?;
        }
        menu.append(&PredefinedMenuItem::separator())?;
    }
    let installed = Submenu::new(
        menu_text(&model.installed_title),
        !model.installed.is_empty(),
    );
    for build in &model.installed {
        installed.append(&MenuItem::with_id(
            format!("{LAUNCH_PREFIX}{}", build.id.0),
            menu_text(&build.label),
            true,
            None,
        ))?;
    }
    menu.append(&installed)?;
    menu.append(&MenuItem::new(menu_text(&model.running), false, None))?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&MenuItem::with_id(
        CHECK_ID,
        menu_text(&model.check),
        true,
        None,
    ))?;
    menu.append(&MenuItem::with_id(
        CHECK_APP_ID,
        menu_text(&model.check_app),
        true,
        None,
    ))?;
    if let Some(download) = &model.download_app {
        menu.append(&MenuItem::with_id(
            DOWNLOAD_APP_ID,
            menu_text(download),
            true,
            None,
        ))?;
    }
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&MenuItem::with_id(
        QUIT_ID,
        menu_text(&model.quit),
        true,
        None,
    ))?;
    Ok(())
}

pub(crate) use imp::Tray;

#[cfg(not(target_os = "linux"))]
mod imp {
    use anyhow::{Context as _, Result};
    use tray_icon::menu::Menu;
    use tray_icon::{TrayIcon, TrayIconBuilder};

    use super::{TrayModel, fill};

    /// The tray icon, owned by the window's thread.
    pub(crate) struct Tray {
        icon: TrayIcon,
        menu: Menu,
    }

    impl Tray {
        /// Creates the icon. Must run on the thread of the event loop, after it started.
        ///
        /// # Errors
        ///
        /// Returns an error if the platform refuses the icon or the menu.
        pub(crate) fn new(model: &TrayModel) -> Result<Self> {
            let menu = Menu::new();
            fill(&menu, model).context("cannot build the tray menu")?;
            let icon = TrayIconBuilder::new()
                .with_id("kybos")
                .with_menu(Box::new(menu.clone()))
                .with_menu_on_left_click(false)
                .with_tooltip(&model.tooltip)
                .with_icon(crate::icon::tray_icon().context("invalid tray icon")?)
                .build()
                .context("cannot create the tray icon")?;
            Ok(Self { icon, menu })
        }

        /// Shows `model` in the menu and the tooltip.
        pub(crate) fn update(&self, model: &TrayModel) {
            if let Err(err) = fill(&self.menu, model) {
                log::warn!("cannot update the tray menu: {err}");
            }
            if let Err(err) = self.icon.set_tooltip(Some(&model.tooltip)) {
                log::warn!("cannot update the tray tooltip: {err}");
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::sync::mpsc::{self, Sender};
    use std::thread;
    use std::time::Duration;

    use anyhow::{Context as _, Result, anyhow};
    use gtk::glib;
    use tray_icon::TrayIconBuilder;
    use tray_icon::menu::Menu;

    use super::{TrayModel, fill};

    /// How often the GTK thread picks up menu changes.
    const POLL_INTERVAL: Duration = Duration::from_millis(250);

    /// Handle of the tray icon that lives on a GTK thread.
    pub(crate) struct Tray {
        models: Sender<TrayModel>,
    }

    impl Tray {
        /// Starts the GTK thread and creates the icon on it.
        ///
        /// # Errors
        ///
        /// Returns an error if GTK cannot be initialised or the icon cannot be created.
        pub(crate) fn new(model: &TrayModel) -> Result<Self> {
            let (models, receiver) = mpsc::channel::<TrayModel>();
            let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
            let initial = model.clone();
            thread::Builder::new()
                .name("kybos-tray".to_owned())
                .spawn(move || {
                    if let Err(err) = gtk::init() {
                        let _ = ready_tx.send(Err(format!("cannot initialise GTK: {err}")));
                        return;
                    }
                    let menu = Menu::new();
                    let built = fill(&menu, &initial)
                        .map_err(|e| e.to_string())
                        .and_then(|()| {
                            let icon = crate::icon::tray_icon().map_err(|e| e.to_string())?;
                            TrayIconBuilder::new()
                                .with_id("kybos")
                                .with_menu(Box::new(menu.clone()))
                                .with_tooltip(&initial.tooltip)
                                .with_icon(icon)
                                .build()
                                .map_err(|e| e.to_string())
                        });
                    let tray = match built {
                        Ok(tray) => tray,
                        Err(err) => {
                            let _ = ready_tx.send(Err(err));
                            return;
                        }
                    };
                    let _ = ready_tx.send(Ok(()));
                    glib::timeout_add_local(POLL_INTERVAL, move || {
                        if let Some(model) = receiver.try_iter().last() {
                            if let Err(err) = fill(&menu, &model) {
                                log::warn!("cannot update the tray menu: {err}");
                            }
                            let _ = tray.set_tooltip(Some(&model.tooltip));
                        }
                        glib::ControlFlow::Continue
                    });
                    gtk::main();
                })
                .context("cannot start the tray thread")?;
            ready_rx
                .recv()
                .map_err(|_| anyhow!("the tray thread stopped"))?
                .map_err(|err| anyhow!(err))?;
            Ok(Self { models })
        }

        /// Shows `model` in the menu.
        pub(crate) fn update(&self, model: &TrayModel) {
            let _ = self.models.send(model.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_ids_map_to_commands() {
        assert_eq!(command_for("show"), Some(TrayCommand::Show));
        assert_eq!(command_for("quit"), Some(TrayCommand::Quit));
        assert_eq!(command_for("check"), Some(TrayCommand::CheckUpdates));
        assert_eq!(command_for("check-app"), Some(TrayCommand::CheckAppRelease));
        assert_eq!(
            command_for("download-app"),
            Some(TrayCommand::OpenAppRelease)
        );
        assert_eq!(
            command_for("fav:4.2.3-windows-x64"),
            Some(TrayCommand::Launch(BuildId("4.2.3-windows-x64".to_owned())))
        );
        assert_eq!(
            command_for("launch:5.0.1-linux-x64"),
            Some(TrayCommand::Launch(BuildId("5.0.1-linux-x64".to_owned())))
        );
        assert_eq!(command_for("launch:"), None);
        assert_eq!(command_for("other"), None);
    }

    #[test]
    fn ampersands_are_escaped() {
        assert_eq!(menu_text("Light & dark"), "Light && dark");
    }
}
