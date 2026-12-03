//! What the desktop app remembers for the signed-in user between runs.

use std::path::PathBuf;

use matools_desktop::{Position, SettingsFile, ThemeChoice};

/// A settings file path in a fresh folder of its own.
fn fresh_path(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "matools-desktop-test-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir.join("desktop.json")
}

#[test]
fn a_new_user_follows_windows_and_has_restore_at_sign_in_on() {
    let file = SettingsFile::load(fresh_path("new-user"));

    let settings = file.settings();
    assert_eq!(settings.theme, ThemeChoice::System);
    assert!(settings.restore_at_sign_in);
    assert!(settings.widgets.is_empty());
}

#[test]
fn open_widgets_with_their_place_size_and_pin_are_remembered() {
    let path = fresh_path("remembered");
    let mut file = SettingsFile::load(path.clone());
    let ping = file.widget_opened("ping", "large");
    let dhcp = file.widget_opened("dhcp", "medium");
    file.widget_moved(&ping, Position { x: 120, y: -40 });
    file.widget_pinned(&ping, true);
    file.widget_resized(&dhcp, "small");
    file.save().expect("settings saved");

    let reloaded = SettingsFile::load(path);

    let widgets = &reloaded.settings().widgets;
    assert_eq!(widgets.len(), 2);
    assert_eq!(widgets[0].id, ping);
    assert_eq!(widgets[0].tool, "ping");
    assert_eq!(widgets[0].size, "large");
    assert_eq!(widgets[0].position, Some(Position { x: 120, y: -40 }));
    assert!(widgets[0].pinned);
    assert_eq!(widgets[1].tool, "dhcp");
    assert_eq!(widgets[1].size, "small");
    assert_eq!(widgets[1].position, None);
    assert!(!widgets[1].pinned);
    assert_ne!(ping, dhcp);
}
