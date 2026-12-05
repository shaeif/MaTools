//! The per-user settings file: which widgets are open and where, the theme
//! override, the restore-at-sign-in switch and when updates were last
//! looked for.
//!
//! The desktop app keeps it in the user's app config folder. The file is
//! versioned ([`SETTINGS_VERSION`]) so later releases can migrate it.

use std::io;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Bumped when the file's layout changes in a way older code cannot read.
pub const SETTINGS_VERSION: u32 = 1;

/// How often GitHub is asked for a new version.
pub const UPDATE_CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// Whether it is time to ask GitHub for a new version: never asked, a day
/// since the last time, or the clock was turned back past it.
pub fn update_check_due(last_check: Option<u64>, now: SystemTime) -> bool {
    let now = seconds(now);
    match last_check {
        None => true,
        Some(last) => now < last || now - last >= UPDATE_CHECK_EVERY.as_secs(),
    }
}

fn seconds(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Tool name of the Toolbox widget.
pub const TOOLBOX: &str = "toolbox";

/// How the desktop app was started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Launch {
    /// By Windows when the user signed in (the `--autostarted` argument).
    AtSignIn,
    /// By the user, from the Start menu or a shortcut.
    ByUser,
}

/// How widgets are coloured.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    /// Follow the Windows light/dark setting.
    #[default]
    System,
    Light,
    Dark,
}

/// Top-left corner of a widget window, in physical (device) pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    pub x: i32,
    pub y: i32,
}

/// A widget window's size, in logical pixels (as the widgets are designed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Extent {
    pub width: u32,
    pub height: u32,
}

/// One widget on the desktop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenWidget {
    /// Unique among open widgets; also the window label, e.g. `widget-3`.
    pub id: String,
    /// Tool name as used in the page address, e.g. `ping`, `toolbox`.
    pub tool: String,
    /// `small`, `medium` or `large`.
    pub size: String,
    /// Where it was last placed; `None` until it is first moved.
    #[serde(default)]
    pub position: Option<Position>,
    #[serde(default)]
    pub pinned: bool,
    /// The size the user dragged the window to; `None` for its size's own.
    #[serde(default)]
    pub extent: Option<Extent>,
}

/// Everything in the settings file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopSettings {
    pub version: u32,
    #[serde(default)]
    pub theme: ThemeChoice,
    #[serde(default = "on")]
    pub restore_at_sign_in: bool,
    #[serde(default)]
    pub widgets: Vec<OpenWidget>,
    /// When GitHub was last asked for a new version, in seconds since 1970.
    #[serde(default)]
    pub last_update_check: Option<u64>,
}

fn on() -> bool {
    true
}

impl Default for DesktopSettings {
    fn default() -> Self {
        DesktopSettings {
            version: SETTINGS_VERSION,
            theme: ThemeChoice::System,
            restore_at_sign_in: true,
            widgets: Vec::new(),
            last_update_check: None,
        }
    }
}

/// The settings file and its contents in memory. Changes are kept in memory
/// until [`SettingsFile::save`].
#[derive(Debug)]
pub struct SettingsFile {
    path: PathBuf,
    settings: DesktopSettings,
}

impl SettingsFile {
    /// Reads the file. A missing or unreadable file gives the defaults (the
    /// problem is logged), so the app always starts.
    pub fn load(path: PathBuf) -> Self {
        let settings = match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str(&text) {
                Ok(settings) => settings,
                Err(error) => {
                    tracing::warn!(%error, path = %path.display(), "settings file unreadable, using defaults");
                    DesktopSettings::default()
                }
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => DesktopSettings::default(),
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "could not read the settings file, using defaults");
                DesktopSettings::default()
            }
        };
        SettingsFile { path, settings }
    }

    /// Writes the file, creating its folder if needed.
    pub fn save(&self) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(&self.settings).map_err(io::Error::other)?;
        // Write then rename, so a crash mid-write never leaves half a file.
        let temporary = self.path.with_extension("json.new");
        std::fs::write(&temporary, text)?;
        std::fs::rename(&temporary, &self.path)
    }

    pub fn settings(&self) -> &DesktopSettings {
        &self.settings
    }

    /// Records a newly opened widget and returns its id.
    pub fn widget_opened(&mut self, tool: &str, size: &str) -> String {
        let next = self
            .settings
            .widgets
            .iter()
            .filter_map(|w| w.id.strip_prefix("widget-")?.parse::<u32>().ok())
            .max()
            .map_or(1, |n| n + 1);
        let id = format!("widget-{next}");
        self.settings.widgets.push(OpenWidget {
            id: id.clone(),
            tool: tool.to_owned(),
            size: size.to_owned(),
            position: None,
            pinned: false,
            extent: None,
        });
        id
    }

    /// The widget for `tool`: the one already open, else a newly recorded
    /// one at `size`. `true` with a new widget.
    pub fn open_tool(&mut self, tool: &str, size: &str) -> (String, bool) {
        match self.settings.widgets.iter().find(|w| w.tool == tool) {
            Some(open) => (open.id.clone(), false),
            None => (self.widget_opened(tool, size), true),
        }
    }

    pub fn widget_moved(&mut self, id: &str, position: Position) {
        if let Some(widget) = self.widget_mut(id) {
            widget.position = Some(position);
        }
    }

    pub fn widget_pinned(&mut self, id: &str, pinned: bool) {
        if let Some(widget) = self.widget_mut(id) {
            widget.pinned = pinned;
        }
    }

    /// Small, medium or large chosen: the window takes that size's shape.
    pub fn widget_resized(&mut self, id: &str, size: &str) {
        if let Some(widget) = self.widget_mut(id) {
            widget.size = size.to_owned();
            widget.extent = None;
        }
    }

    /// The window is now `extent` big; `design` is its size's own shape. Only
    /// a bigger size (one the user dragged its edge to) is kept, so a widget
    /// never dragged follows its size's shape in later versions. (A pixel
    /// over is rounding from the screen's scaling, not a drag.)
    pub fn widget_stretched(&mut self, id: &str, extent: Extent, design: Extent) {
        let dragged = extent.width > design.width + 1 || extent.height > design.height + 1;
        if let Some(widget) = self.widget_mut(id) {
            widget.extent = dragged.then_some(extent);
        }
    }

    /// The user closed the widget: it is not reopened at the next start.
    pub fn widget_closed(&mut self, id: &str) {
        self.settings.widgets.retain(|w| w.id != id);
    }

    pub fn set_theme(&mut self, theme: ThemeChoice) {
        self.settings.theme = theme;
    }

    pub fn set_restore_at_sign_in(&mut self, on: bool) {
        self.settings.restore_at_sign_in = on;
    }

    /// Records that GitHub was asked for a new version at `at`.
    pub fn update_checked(&mut self, at: SystemTime) {
        self.settings.last_update_check = Some(seconds(at));
    }

    /// The widgets to open when the app starts.
    ///
    /// At sign-in the saved widgets come back only if restore is on. Started
    /// by the user, the saved widgets come back and the Toolbox is always
    /// among them (it is added and remembered if it was closed).
    pub fn widgets_at_start(&mut self, launch: Launch) -> Vec<OpenWidget> {
        match launch {
            Launch::AtSignIn if !self.settings.restore_at_sign_in => Vec::new(),
            Launch::AtSignIn => self.settings.widgets.clone(),
            Launch::ByUser => {
                if !self.settings.widgets.iter().any(|w| w.tool == TOOLBOX) {
                    self.widget_opened(TOOLBOX, "large");
                }
                self.settings.widgets.clone()
            }
        }
    }

    /// The widget with this id, if it is open.
    pub fn widget(&self, id: &str) -> Option<&OpenWidget> {
        self.settings.widgets.iter().find(|w| w.id == id)
    }

    fn widget_mut(&mut self, id: &str) -> Option<&mut OpenWidget> {
        self.settings.widgets.iter_mut().find(|w| w.id == id)
    }
}
