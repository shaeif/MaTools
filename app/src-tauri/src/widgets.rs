//! Widget windows: one frameless window per open widget, labelled with the
//! widget's id. Opening, moving, pinning, resizing and closing are kept in
//! the per-user settings file (`matools-desktop`), so the same widgets come
//! back at the next start.
//!
//! The commands here mirror the `WidgetWindow` interface in
//! `app/src/lib/window/widget-window.ts`.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use matools_desktop::layout::{self, Rect};
use matools_desktop::{
    Accent, Area, Extent, OpenWidget, Position, SettingsFile, TOOLBOX, ThemeChoice,
};
use serde::Serialize;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Window, WindowEvent,
};

/// Event every widget hears when the preferences change.
const PREFERENCES_CHANGED: &str = "preferences-changed";
/// Event a widget hears when it was opened again while already open: it
/// flashes its border so the eye finds it.
const WIDGET_FLASH: &str = "widget-flash";
/// How long a dragged widget must stay still, with the mouse button up,
/// before it snaps into line.
const SETTLE: Duration = Duration::from_millis(120);
/// The About MaTools widget's tool name (see `app/src/widgets/registry.ts`).
pub const ABOUT: &str = "about";

/// The desktop app's state, shared by every window and the tray.
pub struct Desktop {
    settings: Mutex<SettingsFile>,
    accent: Mutex<Option<Accent>>,
    /// A widget moved since the settings were last saved.
    moved: AtomicBool,
    /// Quit was chosen: windows closing now are not closed by the user.
    quitting: AtomicBool,
    /// The widget moved last, and when: snapped once it settles.
    last_move: Mutex<Option<(String, Instant)>>,
    /// Each shown widget's size's own shape, by window label: only a bigger
    /// size, dragged to by the user, is remembered.
    designs: Mutex<HashMap<String, Extent>>,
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
            last_move: Mutex::new(None),
            designs: Mutex::new(HashMap::new()),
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

    pub fn restore_at_sign_in(&self) -> bool {
        self.settings().settings().restore_at_sign_in
    }

    pub fn set_restore_at_sign_in(&self, on: bool) {
        self.change(|settings| settings.set_restore_at_sign_in(on));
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
        return bring_to_front(&window);
    }
    let url = WebviewUrl::App(widget_url(&widget.tool, &widget.size).into());
    let window = WebviewWindowBuilder::new(app, &widget.id, url)
        .title("MaTools")
        .decorations(false)
        .shadow(true)
        // Drag an edge or corner to make it bigger than its size's own shape
        // (the smallest it goes; see `widget_show`).
        .resizable(true)
        .maximizable(false)
        .minimizable(false)
        .skip_taskbar(true)
        .always_on_top(widget.pinned)
        .inner_size(376.0, 608.0)
        .visible(false)
        .build()?;
    if let Some(position) = widget.position
        && on_a_screen(app, position)
    {
        window.set_position(PhysicalPosition::new(position.x, position.y))?;
    }
    Ok(())
}

/// Shows an open widget above other windows and flashes its border.
fn bring_to_front(window: &WebviewWindow) -> tauri::Result<()> {
    window.show()?;
    window.unminimize()?;
    window.set_focus()?;
    window.emit_to(window.label(), WIDGET_FLASH, ())
}

/// The usable area of every screen, without the taskbar.
fn screens(app: &AppHandle) -> Vec<Area> {
    app.available_monitors()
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
        .collect()
}

/// Whether a saved position is still on one of the screens (one may have
/// been unplugged since).
fn on_a_screen(app: &AppHandle, position: Position) -> bool {
    matools_desktop::on_screen(position, &screens(app))
}

/// The part of a widget window you can see. The outer window is larger: a
/// frameless window keeps an invisible border around it for its shadow.
fn rect_of(window: &WebviewWindow) -> Option<Rect> {
    let position = window.inner_position().ok()?;
    let size = window.inner_size().ok()?;
    Some(Rect {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
    })
}

/// Moves a widget so the part you can see starts at `spot`.
fn move_to(window: &WebviewWindow, spot: Position) -> tauri::Result<()> {
    let outer = window.outer_position()?;
    let inner = window.inner_position()?;
    window.set_position(PhysicalPosition::new(
        spot.x - (inner.x - outer.x),
        spot.y - (inner.y - outer.y),
    ))
}

/// The other widgets on screen, the Toolbox first.
fn other_widgets(app: &AppHandle, except: &str) -> Vec<Rect> {
    let desktop = app.state::<Desktop>();
    let mut windows: Vec<(bool, Rect)> = app
        .webview_windows()
        .values()
        // Shown, or about to be shown where it was saved (widgets being
        // restored at start-up appear one by one).
        .filter(|w| {
            w.label() != except
                && (w.is_visible().unwrap_or(false)
                    || desktop
                        .settings()
                        .widget(w.label())
                        .and_then(|widget| widget.position)
                        .is_some_and(|position| on_a_screen(app, position)))
        })
        .filter_map(|w| {
            let toolbox = desktop
                .settings()
                .widget(w.label())
                .is_some_and(|widget| widget.tool == TOOLBOX);
            Some((toolbox, rect_of(w)?))
        })
        .collect();
    windows.sort_by_key(|(toolbox, _)| !*toolbox);
    windows.into_iter().map(|(_, rect)| rect).collect()
}

/// Puts a widget shown for the first time (or whose screen is gone) in a
/// free place: the Toolbox in the bottom-right corner, others beside the
/// widgets already open.
fn place(window: &WebviewWindow) -> tauri::Result<()> {
    let app = window.app_handle();
    let (tool, saved) = {
        let desktop = app.state::<Desktop>();
        let settings = desktop.settings();
        match settings.widget(window.label()) {
            Some(widget) => (widget.tool.clone(), widget.position),
            None => return Ok(()),
        }
    };
    if saved.is_some_and(|position| on_a_screen(app, position)) {
        return Ok(());
    }
    let size = window.inner_size()?;
    let spot = if tool == TOOLBOX {
        app.primary_monitor()?.map(|monitor| {
            let area = monitor.work_area();
            layout::corner(
                size.width,
                size.height,
                &Area {
                    x: area.position.x,
                    y: area.position.y,
                    width: area.size.width,
                    height: area.size.height,
                },
            )
        })
    } else {
        layout::place_new(
            size.width,
            size.height,
            &other_widgets(app, window.label()),
            &screens(app),
        )
    };
    match spot {
        Some(spot) => move_to(window, spot),
        None => Ok(()),
    }
}

/// Snaps the widget dragged last into line once it has settled and the
/// mouse button is up. Called often by the housekeeping thread.
pub fn snap_settled(app: &AppHandle) {
    let label = {
        let desktop = app.state::<Desktop>();
        let mut last = desktop.last_move.lock().unwrap_or_else(|e| e.into_inner());
        match &*last {
            Some((_, at)) if at.elapsed() >= SETTLE && !matools_desktop::left_button_down() => {
                last.take().map(|(label, _)| label)
            }
            _ => None,
        }
    };
    let Some(window) = label.and_then(|label| app.get_webview_window(&label)) else {
        return;
    };
    let Some(moving) = rect_of(&window) else {
        return;
    };
    let target = layout::snap(moving, &other_widgets(app, window.label()), &screens(app));
    if (target.x, target.y) != (moving.x, moving.y)
        && let Err(error) = move_to(&window, target)
    {
        tracing::warn!(%error, "could not snap a widget into line");
    }
}

/// Whether the widgets are in view: some are showing, and none is behind
/// another app's window.
pub fn in_view(app: &AppHandle) -> bool {
    #[cfg(windows)]
    return matools_desktop::in_view(&handles(app));
    #[cfg(not(windows))]
    app.webview_windows()
        .values()
        .any(|w| w.is_visible().unwrap_or(false))
}

/// Every widget's window handle.
#[cfg(windows)]
fn handles(app: &AppHandle) -> Vec<isize> {
    app.webview_windows()
        .values()
        .filter_map(|w| Some(w.hwnd().ok()?.0 as isize))
        .collect()
}

/// Hides every widget if they are in view, else shows them all in front.
pub fn toggle_all(app: &AppHandle) {
    if in_view(app) {
        hide_all(app);
    } else {
        show_all(app);
    }
}

/// Brings the Toolbox to the front, opening it if it is closed.
pub fn open_toolbox(app: &AppHandle) {
    open_tool(app, TOOLBOX);
}

/// Opens a tool's large widget, or brings it to the front if it is open.
pub fn open_tool(app: &AppHandle, tool: &str) {
    let desktop = app.state::<Desktop>();
    let mut id = String::new();
    desktop.change(|settings| id = settings.open_tool(tool, "large").0);
    let widget = desktop.settings().widget(&id).cloned();
    if let Some(widget) = widget
        && let Err(error) = open(app, &widget)
    {
        tracing::warn!(%error, tool, "could not open the widget");
    }
}

/// Opens a Toolbox widget when none is open, else shows every widget, in
/// front of other apps.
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
    #[cfg(windows)]
    matools_desktop::bring_forward(&handles(app), |front| {
        let front = windows
            .values()
            .find(|w| w.hwnd().is_ok_and(|h| h.0 as isize == front));
        if let Some(window) = front {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    });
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
    crate::tray::refresh(app);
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
            *desktop.last_move.lock().unwrap_or_else(|e| e.into_inner()) =
                Some((window.label().to_owned(), Instant::now()));
        }
        // Only once shown: a new window is first sized while hidden.
        WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => {
            let (Ok(true), Ok(scale)) = (window.is_visible(), window.scale_factor()) else {
                return;
            };
            let design = desktop
                .designs
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(window.label())
                .copied();
            let Some(design) = design else {
                return;
            };
            let size = size.to_logical::<f64>(scale);
            desktop.settings().widget_stretched(
                window.label(),
                Extent {
                    width: size.width.round() as u32,
                    height: size.height.round() as u32,
                },
                design,
            );
            // Saved shortly after, like a move, not on every step of a drag.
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

/// Shows the widget at its size's shape (`width` × `height`, also the
/// smallest it can be dragged to), or at the bigger size the user dragged it
/// to before.
#[tauri::command]
pub fn widget_show(
    window: WebviewWindow,
    desktop: tauri::State<'_, Desktop>,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let dragged = desktop
        .settings()
        .widget(window.label())
        .and_then(|w| w.extent);
    let (shown_width, shown_height) = match dragged {
        Some(extent) => (
            f64::from(extent.width).max(width),
            f64::from(extent.height).max(height),
        ),
        None => (width, height),
    };
    desktop
        .designs
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(
            window.label().to_owned(),
            Extent {
                width: width.round() as u32,
                height: height.round() as u32,
            },
        );
    window
        .set_min_size(Some(LogicalSize::new(width, height)))
        .and_then(|()| window.set_size(LogicalSize::new(shown_width, shown_height)))
        .and_then(|()| place(&window))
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
    // A tool already open is brought to the front, not opened twice.
    let mut widget = None;
    desktop.change(|settings| {
        let (id, _) = settings.open_tool(&tool, &size);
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
