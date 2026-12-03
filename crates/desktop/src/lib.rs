//! Per-user state of the MaTools desktop app, kept out of the Tauri shell so
//! it can be tested and checked for Windows on its own.
//!
//! - [`settings`]: the per-user settings file (open widgets, theme override,
//!   restore at sign-in) and which widgets open at start.
//! - [`appearance`]: the Windows accent colour and keeping widgets on screen.
//! - [`start_service`]: asks Windows to start the MaTools Service.

pub mod appearance;
pub mod settings;
#[cfg(windows)]
mod windows;

pub use appearance::{Accent, Area, on_screen};
pub use settings::{
    DesktopSettings, Launch, OpenWidget, Position, SETTINGS_VERSION, SettingsFile, TOOLBOX, ThemeChoice,
};

/// Asks Windows to start the MaTools Service. The signed-in user needs the
/// right to start it, which the installer grants.
pub fn start_service() -> std::io::Result<()> {
    #[cfg(windows)]
    {
        windows::start_service()
    }
    #[cfg(not(windows))]
    {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "start the development service with `cargo run -p matools-service -- --console`",
        ))
    }
}
