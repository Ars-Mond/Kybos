//! The window and tray icons, rasterised from [`kybos_ui::mark`] at run time.

/// Icon for the window title bar and task bar.
pub(crate) fn window_icon() -> egui::IconData {
    const SIZE: u32 = 64;
    egui::IconData {
        rgba: kybos_ui::mark::rgba(SIZE),
        width: SIZE,
        height: SIZE,
    }
}

/// Icon for the notification area.
///
/// # Errors
///
/// Returns [`tray_icon::BadIcon`] if the platform rejects the pixel data.
pub(crate) fn tray_icon() -> Result<tray_icon::Icon, tray_icon::BadIcon> {
    const SIZE: u32 = 32;
    tray_icon::Icon::from_rgba(kybos_ui::mark::rgba(SIZE), SIZE, SIZE)
}
