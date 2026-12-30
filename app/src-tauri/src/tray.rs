//! The tray icon, home of the widgets. A left click (or Ctrl+Alt+M) hides
//! every widget, or shows them in front when hidden or behind other apps. The menu also opens the
//! Toolbox or About MaTools, switches restoring widgets at sign-in, says which servers are
//! running, and quits. While any server runs the icon carries a green dot.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use matools_protocol::service::Server;
use serde::Deserialize;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

use crate::widgets::{self, Desktop};

const TRAY_ID: &str = "matools";
/// Servers in the order the tray names them.
const SERVER_ORDER: [Server; 6] = [
    Server::Dhcp,
    Server::Tftp,
    Server::Syslog,
    Server::Neighbors,
    Server::Iperf,
    Server::Capture,
];

/// The tray's text, from `app/src/lib/text/tray.en.json`, which the widgets
/// read too.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TrayText {
    tooltip: String,
    tooltip_running: String,
    show: String,
    hide: String,
    shortcut: String,
    open_toolbox: String,
    restore: String,
    none_running: String,
    running: String,
    about: String,
    quit: String,
    servers: ServerNames,
}

#[derive(Deserialize)]
struct ServerNames {
    dhcp: String,
    tftp: String,
    syslog: String,
    neighbors: String,
    iperf: String,
    capture: String,
}

impl ServerNames {
    fn of(&self, server: Server) -> &str {
        match server {
            Server::Dhcp => &self.dhcp,
            Server::Tftp => &self.tftp,
            Server::Syslog => &self.syslog,
            Server::Neighbors => &self.neighbors,
            Server::Iperf => &self.iperf,
            Server::Capture => &self.capture,
        }
    }
}

fn text() -> TrayText {
    serde_json::from_str(include_str!("../../src/lib/text/tray.en.json"))
        .expect("tray.en.json is part of the build and checked by its tests")
}

/// The menu items that change, and what the icon shows.
pub struct Tray {
    text: TrayText,
    toggle: MenuItem<tauri::Wry>,
    restore: CheckMenuItem<tauri::Wry>,
    running_line: MenuItem<tauri::Wry>,
    icon: Option<Image<'static>>,
    icon_running: Option<Image<'static>>,
    running: Mutex<HashSet<Server>>,
    /// What the tray shows now, so it is only redrawn on a change.
    shown: Mutex<Option<(bool, bool, Vec<Server>)>>,
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let text = text();
    let restore_on = app.state::<Desktop>().restore_at_sign_in();
    let toggle = MenuItem::with_id(app, "toggle", &text.hide, true, Some(&text.shortcut))?;
    let open_toolbox = MenuItem::with_id(app, "toolbox", &text.open_toolbox, true, None::<&str>)?;
    let restore = CheckMenuItem::with_id(
        app,
        "restore",
        &text.restore,
        true,
        restore_on,
        None::<&str>,
    )?;
    let running_line = MenuItem::with_id(app, "running", &text.none_running, false, None::<&str>)?;
    let about = MenuItem::with_id(app, "about", &text.about, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", &text.quit, true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &toggle,
            &open_toolbox,
            &PredefinedMenuItem::separator(app)?,
            &restore,
            &running_line,
            &PredefinedMenuItem::separator(app)?,
            &about,
            &quit,
        ],
    )?;

    let icon = app
        .default_window_icon()
        .map(|icon| icon.clone().to_owned());
    let icon_running = icon.as_ref().map(|icon| {
        Image::new_owned(
            with_dot(icon.rgba(), icon.width(), icon.height()),
            icon.width(),
            icon.height(),
        )
    });

    let double_click = AtomicBool::new(false);
    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(&text.tooltip)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "toggle" => follow_menu(app),
            "toolbox" => {
                widgets::open_toolbox(app);
                refresh(app);
            }
            "about" => {
                widgets::open_tool(app, widgets::ABOUT);
                refresh(app);
            }
            "restore" => {
                let desktop = app.state::<Desktop>();
                let on = !desktop.restore_at_sign_in();
                desktop.set_restore_at_sign_in(on);
                widgets::broadcast_preferences(app);
            }
            "quit" => {
                app.state::<Desktop>().quit();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(move |tray, event| match event {
            // Its second release would undo what the first click did.
            TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => double_click.store(true, Ordering::SeqCst),
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } if !double_click.swap(false, Ordering::SeqCst) => {
                toggle_widgets(tray.app_handle());
            }
            _ => {}
        });
    if let Some(icon) = &icon {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;

    app.manage(Tray {
        text,
        toggle,
        restore,
        running_line,
        icon,
        icon_running,
        running: Mutex::new(HashSet::new()),
        shown: Mutex::new(None),
    });
    refresh(app);
    Ok(())
}

/// Hides every widget, or shows them all in front when they are hidden or
/// behind another app.
pub fn toggle_widgets(app: &AppHandle) {
    widgets::toggle_all(app);
    refresh(app);
}

/// Does what the menu's first item says: Hide widgets or Show widgets.
fn follow_menu(app: &AppHandle) {
    let says_hide = app.try_state::<Tray>().is_some_and(|tray| {
        let shown = tray.shown.lock().unwrap_or_else(|e| e.into_inner());
        shown.as_ref().is_some_and(|(in_view, ..)| *in_view)
    });
    if says_hide {
        widgets::hide_all(app);
    } else {
        widgets::show_all(app);
    }
    refresh(app);
}

/// A server started (`on`) or stopped in the MaTools Service.
pub fn server_changed(app: &AppHandle, server: Server, on: bool) {
    if let Some(tray) = app.try_state::<Tray>() {
        let mut running = tray.running.lock().unwrap_or_else(|e| e.into_inner());
        if on {
            running.insert(server);
        } else {
            running.remove(&server);
        }
    }
    refresh(app);
}

/// Every server running now (none when the service went away).
pub fn set_running(app: &AppHandle, servers: impl IntoIterator<Item = Server>) {
    if let Some(tray) = app.try_state::<Tray>() {
        let mut running = tray.running.lock().unwrap_or_else(|e| e.into_inner());
        running.clear();
        running.extend(servers);
    }
    refresh(app);
}

/// Brings the menu and icon in line with the widgets, the restore setting
/// and the running servers. Cheap when nothing changed.
pub fn refresh(app: &AppHandle) {
    let Some(tray) = app.try_state::<Tray>() else {
        return;
    };
    let in_view = widgets::in_view(app);
    let restore = app.state::<Desktop>().restore_at_sign_in();
    let running: Vec<Server> = {
        let set = tray.running.lock().unwrap_or_else(|e| e.into_inner());
        SERVER_ORDER
            .into_iter()
            .filter(|s| set.contains(s))
            .collect()
    };
    let now = (in_view, restore, running);
    {
        let mut shown = tray.shown.lock().unwrap_or_else(|e| e.into_inner());
        if shown.as_ref() == Some(&now) {
            return;
        }
        *shown = Some(now.clone());
    }
    let (in_view, restore, running) = now;
    let text = &tray.text;
    let _ = tray
        .toggle
        .set_text(if in_view { &text.hide } else { &text.show });
    let _ = tray.restore.set_checked(restore);
    let names = running
        .iter()
        .map(|s| text.servers.of(*s))
        .collect::<Vec<_>>()
        .join(", ");
    let (line, tooltip, image) = if running.is_empty() {
        (text.none_running.clone(), text.tooltip.clone(), &tray.icon)
    } else {
        (
            text.running.replace("{servers}", &names),
            text.tooltip_running.replace("{servers}", &names),
            &tray.icon_running,
        )
    };
    let _ = tray.running_line.set_text(line);
    if let Some(tray_icon) = app.tray_by_id(TRAY_ID) {
        let _ = tray_icon.set_tooltip(Some(tooltip));
        if let Some(image) = image {
            let _ = tray_icon.set_icon(Some(image.clone()));
        }
    }
}

/// The icon's pixels with a green dot, ringed in dark grey so it shows on
/// light and dark taskbars, in the bottom-right corner.
fn with_dot(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
    let mut pixels = rgba.to_vec();
    let size = width.min(height) as f32;
    let radius = size * 0.22;
    let ring = (size / 24.0).max(1.0);
    let (cx, cy) = (width as f32 - radius - ring, height as f32 - radius - ring);
    for y in 0..height {
        for x in 0..width {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let distance = (dx * dx + dy * dy).sqrt();
            let colour = if distance <= radius {
                [0x6C, 0xCB, 0x5F, 0xFF]
            } else if distance <= radius + ring {
                [0x1B, 0x1B, 0x1B, 0xFF]
            } else {
                continue;
            };
            let at = ((y * width + x) * 4) as usize;
            pixels[at..at + 4].copy_from_slice(&colour);
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tray_text_is_complete() {
        let text = text();
        let all = [
            &text.tooltip,
            &text.tooltip_running,
            &text.show,
            &text.hide,
            &text.shortcut,
            &text.open_toolbox,
            &text.restore,
            &text.none_running,
            &text.running,
            &text.about,
            &text.quit,
        ];
        assert!(!all.iter().any(|t| t.is_empty()));
        assert!(text.running.contains("{servers}"));
        assert!(text.tooltip_running.contains("{servers}"));
        for server in SERVER_ORDER {
            assert!(!text.servers.of(server).is_empty());
        }
    }

    #[test]
    fn the_running_icon_has_a_green_dot_bottom_right_and_is_unchanged_elsewhere() {
        let (width, height) = (32, 32);
        let blank = vec![0u8; (width * height * 4) as usize];

        let dotted = with_dot(&blank, width, height);

        let pixel = |x: u32, y: u32| {
            let at = ((y * width + x) * 4) as usize;
            dotted[at..at + 4].to_vec()
        };
        assert_eq!(pixel(24, 24), vec![0x6C, 0xCB, 0x5F, 0xFF]);
        assert_eq!(pixel(2, 2), vec![0, 0, 0, 0]);
    }
}
