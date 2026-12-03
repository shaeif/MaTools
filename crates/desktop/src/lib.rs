//! Per-user state of the MaTools desktop app, kept out of the Tauri shell so
//! it can be tested and checked for Windows on its own.
//!
//! - [`settings`]: the per-user settings file (open widgets, theme override,
//!   restore at sign-in).

pub mod settings;

pub use settings::{
    DesktopSettings, Launch, OpenWidget, Position, SETTINGS_VERSION, SettingsFile, TOOLBOX, ThemeChoice,
};
