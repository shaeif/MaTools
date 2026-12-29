//! Per-user state of the MaTools desktop app, kept out of the Tauri shell so
//! it can be tested and checked for Windows on its own.
//!
//! - [`settings`]: the per-user settings file (open widgets, theme override,
//!   restore at sign-in, last update check) and which widgets open at
//!   start, and when to look for updates.
//! - [`appearance`]: the Windows accent colour and keeping widgets on screen.
//! - [`layout`]: snapping dragged widgets and placing new ones.
//! - [`in_view`] and [`bring_forward`]: widgets behind other apps' windows.
//! - [`start_service`]: asks Windows to start the MaTools Service.
//! - [`run_at_sign_in`]: has Windows start the app when the user signs in.
//! - [`on_session_end`]: lets the app end its own way when Windows ends it.
//! - [`approve_this_account`]: asks an administrator to approve a standard
//!   account for changes (ADR 0005).

pub mod appearance;
pub mod layout;
#[cfg(windows)]
mod session_end;
pub mod settings;
mod stacking;
#[cfg(windows)]
mod windows;

pub use appearance::{Accent, Area, on_screen};
pub use layout::Rect;
#[cfg(windows)]
pub use session_end::on_session_end;
pub use settings::{
    DesktopSettings, Extent, Launch, OpenWidget, Position, SETTINGS_VERSION, SettingsFile, TOOLBOX,
    ThemeChoice, UPDATE_CHECK_EVERY, update_check_due,
};
#[cfg(windows)]
pub use stacking::{bring_forward, in_view};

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

/// Whether this is the Microsoft Store version, which runs from a package
/// and has no service.
pub fn packaged() -> bool {
    #[cfg(windows)]
    return windows::packaged();
    #[cfg(not(windows))]
    false
}

/// How asking an administrator to approve this account ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Approval {
    /// Windows' command finished without an error.
    Done,
    /// Nobody approved the Windows prompt.
    Cancelled,
    /// The command failed (e.g. the account was already a member, or the
    /// PC's groups are managed elsewhere); its exit code.
    Failed(u32),
}

/// The built-in Network Configuration Operators group (ADR 0005). Its name
/// differs by language, so it is looked up by this SID.
pub const NETWORK_OPERATORS: &str = "S-1-5-32-556";

/// The arguments for `net.exe` that add `account` (`DOMAIN\name`) to the
/// local `group` (its name on this PC).
pub fn approval_arguments(group: &str, account: &str) -> String {
    format!("localgroup \"{group}\" \"{account}\" /add")
}

/// Asks an administrator, through Windows' own prompt (UAC), to approve
/// the signed-in account for changes: Windows' `net localgroup` command
/// adds it to Network Configuration Operators. An administrator signed in
/// answers Yes or No; on a standard account Windows asks for an
/// administrator's name and password, which MaTools never sees. Waits
/// until the command has finished.
pub fn approve_this_account() -> std::io::Result<Approval> {
    #[cfg(windows)]
    {
        windows::approve_this_account()
    }
    #[cfg(not(windows))]
    {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "approving an account needs Windows",
        ))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_adds_the_account_to_the_group_with_both_names_quoted() {
        assert_eq!(
            approval_arguments("Network Configuration Operators", r"PC-07\Sam Lee"),
            r#"localgroup "Network Configuration Operators" "PC-07\Sam Lee" /add"#
        );
    }

    #[test]
    fn approval_is_asked_for_by_the_built_in_groups_sid() {
        assert_eq!(NETWORK_OPERATORS, "S-1-5-32-556");
    }
}
