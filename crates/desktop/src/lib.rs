//! Per-user state of the MaTools desktop app, kept out of the Tauri shell so
//! it can be tested and checked for Windows on its own.
//!
//! - [`settings`]: the per-user settings file (open widgets, theme override,
//!   restore at sign-in, last update check) and which widgets open at
//!   start, and when to look for updates.
//! - [`appearance`]: the Windows accent colour and keeping widgets on screen.
//! - [`layout`]: snapping dragged widgets and placing new ones.
//! - [`start_service`]: asks Windows to start the MaTools Service.
//! - [`run_at_sign_in`]: has Windows start the app when the user signs in.

pub mod appearance;
pub mod layout;
pub mod settings;
#[cfg(windows)]
mod windows;

pub use appearance::{Accent, Area, on_screen};
pub use layout::Rect;
pub use settings::{
    DesktopSettings, Extent, Launch, OpenWidget, Position, SETTINGS_VERSION, SettingsFile, TOOLBOX,
    ThemeChoice, UPDATE_CHECK_EVERY, update_check_due,
};

/// The argument Windows passes when it starts the app at sign-in.
pub const AUTOSTARTED: &str = "--autostarted";

/// How the app was started, from its command-line arguments.
pub fn launch_from_args<I: IntoIterator<Item = String>>(args: I) -> Launch {
    if args.into_iter().any(|arg| arg == AUTOSTARTED) {
        Launch::AtSignIn
    } else {
        Launch::ByUser
    }
}

/// How this process was started: [`launch_from_args`], or by the startup
/// task of the Microsoft Store version, which passes no arguments.
pub fn launch() -> Launch {
    match launch_from_args(std::env::args()) {
        #[cfg(windows)]
        Launch::ByUser if windows::packaged() && windows::started_by_startup_task() => {
            Launch::AtSignIn
        }
        launch => launch,
    }
}

/// Makes Windows start the desktop app at `exe` with [`AUTOSTARTED`] each
/// time the signed-in user signs in. Which widgets then open is up to
/// [`SettingsFile::widgets_at_start`]: with restore off, only the tray icon.
///
/// The Microsoft Store version can't write the Run key; its package
/// manifest declares a startup task instead, so this does nothing there.
pub fn run_at_sign_in(exe: &std::path::Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        if windows::packaged() {
            return Ok(());
        }
        windows::set_run_at_sign_in(&format!("\"{}\" {AUTOSTARTED}", exe.display()))
    }
    #[cfg(not(windows))]
    {
        let _ = exe;
        Ok(())
    }
}

/// Whether the left mouse button is down: a widget let go is snapped only
/// once the button is up.
pub fn left_button_down() -> bool {
    #[cfg(windows)]
    {
        windows::left_button_down()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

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
