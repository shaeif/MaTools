//! Widget windows: one frameless window per open widget, labelled with the
//! widget's id. Opening, moving, pinning, resizing and closing are kept in
//! the per-user settings file (`matools-desktop`), so the same widgets come
//! back at the next start.
//!
//! The commands here mirror the `WidgetWindow` interface in
//! `app/src/lib/window/widget-window.ts`.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use matools_desktop::{Accent, Area, OpenWidget, Position, SettingsFile, TOOLBOX, ThemeChoice};
use serde::Serialize;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Window, WindowEvent,
};

/// Event every widget hears when the preferences change.
const PREFERENCES_CHANGED: &str = "preferences-changed";

/// The desktop app's state, shared by every window and the tray.
pub struct Desktop {
    settings: Mutex<SettingsFile>,
    accent: Mutex<Option<Accent>>,
    /// A widget moved since the settings were last saved.
    moved: AtomicBool,
    /// Quit was chosen: windows closing now are not closed by the user.
    quitting: AtomicBool,
}

/// Mirrors `Preferences` in `app/src/lib/window/widget-window.ts`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    theme: ThemeChoice,
    restore_at_sign_in: bool,
    accent: Option<Accent>,
}

/// Mirrors `WidgetState` in `app/src/lib/window/widget-window.ts`.
#[derive(Debug, Serialize)]
pub struct WidgetState {
    pinned: bool,
    preferences: Preferences,
}

impl Desktop {
    pub fn new(settings: SettingsFile) -> Self {
        Desktop {
            settings: Mutex::new(settings),
            accent: Mutex::new(Accent::current()),
            moved: AtomicBool::new(false),
            quitting: AtomicBool::new(false),
        }
    }

    fn settings(&self) -> std::sync::MutexGuard<'_, SettingsFile> {
        // A panic while holding the lock leaves plain data behind; keep going.
        self.settings.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn preferences(&self) -> Preferences {
        let settings = self.settings();
        let current = settings.settings();
        Preferences {
            theme: current.theme,
            restore_at_sign_in: current.restore_at_sign_in,
            accent: self
                .accent
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
        }
    }

    /// Changes the settings and writes them to disk.
    fn change(&self, change: impl FnOnce(&mut SettingsFile)) {
        let mut settings = self.settings();
        change(&mut settings);
        save(&settings);
    }

    /// When GitHub was last asked for a new version (seconds since 1970).
    pub fn last_update_check(&self) -> Option<u64> {
        self.settings().settings().last_update_check
    }

    /// Records a check for a new version, and saves it.
    pub fn update_checked(&self, at: std::time::SystemTime) {
        self.change(|settings| settings.update_checked(at));
    }

    /// Writes the settings if a widget moved since the last save.
    pub fn save_moves(&self) {
        if self.moved.swap(false, Ordering::SeqCst) {
            save(&self.settings());
        }
    }

    pub fn quit(&self) {
        self.quitting.store(true, Ordering::SeqCst);
        self.save_moves();
    }

    /// The widgets to open now that the app has started.
    pub fn widgets_at_start(&self, launch: matools_desktop::Launch) -> Vec<OpenWidget> {
        let mut settings = self.settings();
        let widgets = settings.widgets_at_start(launch);
        save(&settings);
        widgets
    }

    /// Checks the Windows accent colour; `true` if it changed.
    pub fn refresh_accent(&self) -> bool {
        let now = Accent::current();
        let mut accent = self.accent.lock().unwrap_or_else(|e| e.into_inner());
        if *accent == now {
            return false;
        }
        *accent = now;
        true
    }
}

fn save(settings: &SettingsFile) {
    if let Err(error) = settings.save() {
        tracing::warn!(%error, "could not save the settings file");
    }
}

/// The page address of a widget. Mirrors `routeHash` in
/// `app/src/lib/window/route.ts`.
pub fn widget_url(tool: &str, size: &str) -> String {
    format!("index.html#/w/{tool}/{size}")
}

/// Opens a window for `widget`. It stays hidden until its screen has sized
/// it (`widget_show`).
pub fn open(app: &AppHandle, widget: &OpenWidget) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(&widget.id) {
        return window.show();
    }
    let url = WebviewUrl::App(widget_url(&widget.tool, &widget.size).into());
    let window = WebviewWindowBuilder::new(app, &widget.id, url)
        .title("MaTools")
        .decorations(false)
        .shadow(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .skip_taskbar(true)
        .always_on_top(widget.pinned)
        .inner_size(376.0, 552.0)
        .visible(false)
        .build()?;
    if let Some(position) = widget.position
        && on_a_screen(app, position)
    {
        window.set_position(PhysicalPosition::new(position.x, position.y))?;
    }
    Ok(())
}

/// Whether a saved position is still on one of the screens (one may have
/// been unplugged since).
fn on_a_screen(app: &AppHandle, position: Position) -> bool {
    let screens: Vec<Area> = app
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|monitor| {
            let area = monitor.work_area();
            Area {
                x: area.position.x,
                y: area.position.y,
                width: area.size.width,
                height: area.size.height,
            }
        })
        .collect();
    matools_desktop::on_screen(position, &screens)
}

/// Opens a Toolbox widget when none is open, else shows every widget.
pub fn show_all(app: &AppHandle) {
    let windows = app.webview_windows();
    if windows.is_empty() {
        let desktop = app.state::<Desktop>();
        let mut widget = None;
        desktop.change(|settings| {
            let id = settings.widget_opened(TOOLBOX, "large");
            widget = settings.widget(&id).cloned();
        });
        if let Some(widget) = widget
            && let Err(error) = open(app, &widget)
        {
            tracing::warn!(%error, "could not open the Toolbox");
        }
        return;
    }
    for window in windows.values() {
        let _ = window.show();
    }
}

pub fn hide_all(app: &AppHandle) {
    for window in app.webview_windows().values() {
        let _ = window.hide();
    }
}

pub fn broadcast_preferences(app: &AppHandle) {
    let preferences = app.state::<Desktop>().preferences();
    if let Err(error) = app.emit(PREFERENCES_CHANGED, preferences) {
        tracing::warn!(%error, "could not tell the widgets about new preferences");
    }
}

/// Keeps the settings in step with what happens to a widget window outside
/// the commands: moving it, or closing it with Alt+F4.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let desktop = window.state::<Desktop>();
    match event {
        WindowEvent::Moved(position) => {
            desktop.settings().widget_moved(
                window.label(),
                Position {
                    x: position.x,
                    y: position.y,
                },
            );
            // Saved shortly after by the housekeeping thread, not on every
            // step of a drag.
            desktop.moved.store(true, Ordering::SeqCst);
        }
        WindowEvent::CloseRequested { .. } if !desktop.quitting.load(Ordering::SeqCst) => {
            desktop.change(|settings| settings.widget_closed(window.label()));
        }
        _ => {}
    }
}

#[tauri::command]
pub fn widget_state(window: WebviewWindow, desktop: tauri::State<'_, Desktop>) -> WidgetState {
    let pinned = desktop
        .settings()
        .widget(window.label())
        .is_some_and(|w| w.pinned);
    WidgetState {
        pinned,
        preferences: desktop.preferences(),
    }
}

#[tauri::command]
pub fn widget_show(window: WebviewWindow, width: f64, height: f64) -> Result<(), String> {
    window
        .set_size(LogicalSize::new(width, height))
        .and_then(|()| window.show())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn widget_set_pinned(
    window: WebviewWindow,
    desktop: tauri::State<'_, Desktop>,
    pinned: bool,
) -> Result<(), String> {
    desktop.change(|settings| settings.widget_pinned(window.label(), pinned));
    window.set_always_on_top(pinned).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn widget_change_size(window: WebviewWindow, desktop: tauri::State<'_, Desktop>, size: String) {
    desktop.change(|settings| settings.widget_resized(window.label(), &size));
}

/// The user closed the widget: it is forgotten and not reopened at the next
/// start. Servers keep running in the MaTools Service.
#[tauri::command]
pub fn widget_close(
    window: WebviewWindow,
    desktop: tauri::State<'_, Desktop>,
) -> Result<(), String> {
    desktop.change(|settings| settings.widget_closed(window.label()));
    window.destroy().map_err(|e| e.to_string())
}

/// Async, so it runs off the main thread: on Windows, a synchronous command
/// that builds a window can stall the new window's web view, which then
/// stays blank.
#[tauri::command]
pub async fn open_widget(
    app: AppHandle,
    desktop: tauri::State<'_, Desktop>,
    tool: String,
    size: String,
) -> Result<(), String> {
    let mut widget = None;
    desktop.change(|settings| {
        let id = settings.widget_opened(&tool, &size);
        widget = settings.widget(&id).cloned();
    });
    match widget {
        Some(widget) => open(&app, &widget).map_err(|e| e.to_string()),
        None => Err("the widget was not recorded".into()),
    }
}

#[tauri::command]
pub fn set_theme(app: AppHandle, desktop: tauri::State<'_, Desktop>, theme: ThemeChoice) {
    desktop.change(|settings| settings.set_theme(theme));
    broadcast_preferences(&app);
}

#[tauri::command]
pub fn set_restore_at_sign_in(app: AppHandle, desktop: tauri::State<'_, Desktop>, on: bool) {
    desktop.change(|settings| settings.set_restore_at_sign_in(on));
    broadcast_preferences(&app);
}

#[cfg(test)]
mod tests {
    /// The widgets talk to the app through Tauri's IPC addresses. If the
    /// page's content security policy blocks them, Tauri falls back to a
    /// slower route on which a new widget window stays blank.
    #[test]
    fn the_content_security_policy_lets_widgets_reach_the_app() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let csp = config["app"]["security"]["csp"].as_str().unwrap();
        let connect = csp
            .split(';')
            .map(str::trim)
            .find(|directive| directive.starts_with("connect-src"))
            .expect("the policy names where the page may connect");
        let sources: Vec<&str> = connect.split_whitespace().collect();
        assert!(sources.contains(&"ipc:"), "{connect}");
        assert!(sources.contains(&"http://ipc.localhost"), "{connect}");
    }
}
