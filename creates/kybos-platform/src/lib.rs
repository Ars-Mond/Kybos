//! Operating system integration for Kybos.
//!
//! - [`autostart`]: start Kybos in the tray when the user signs in.
//! - [`association`]: open `.blend` files through Kybos with the preferred build.
//! - [`instance`]: keep a single running instance and bring its window forward when Kybos is started again.
//! - [`shell`]: open folders and web pages with the system handlers.
//!
//! Windows is configured through the registry of the current user, macOS through LaunchAgents and LaunchServices, Linux through freedesktop.org desktop entries. Nothing here needs administrator rights.

pub mod association;
pub mod autostart;
mod error;
pub mod instance;
pub mod shell;
mod text;

pub use error::PlatformError;
