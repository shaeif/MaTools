//! The tray icon: shows, hides or quits all widgets. A left click shows them.

use serde::Deserialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

use crate::widgets::{self, Desktop};

/// The tray's text, from the app's text catalogue (`tray` in
/// `app/src/lib/text/en.ts`).
#[derive(Deserialize)]
struct TrayText {
    tooltip: String,
    show: String,
    hide: String,
    quit: String,
}

fn text() -> TrayText {
    serde_json::from_str(include_str!("../../src/lib/text/tray.en.json"))
        .expect("tray.en.json is part of the build and checked by its tests")
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let text = text();
    let show = MenuItem::with_id(app, "show", &text.show, true, None::<&str>)?;
    let hide = MenuItem::with_id(app, "hide", &text.hide, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", &text.quit, true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&show, &hide, &separator, &quit])?;

    let mut tray = TrayIconBuilder::with_id("matools")
        .tooltip(&text.tooltip)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => widgets::show_all(app),
            "hide" => widgets::hide_all(app),
            "quit" => {
                app.state::<Desktop>().quit();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                widgets::show_all(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_tray_text_is_complete() {
        let text = super::text();
        assert!(
            ![text.tooltip, text.show, text.hide, text.quit]
                .iter()
                .any(String::is_empty)
        );
    }
}
