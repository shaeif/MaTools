//! What the desktop app remembers for the signed-in user between runs.

use std::path::PathBuf;

use matools_desktop::{Extent, Position, SettingsFile, ThemeChoice};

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

#[test]
fn a_widget_dragged_to_a_size_of_its_own_keeps_it() {
    let path = fresh_path("stretched");
    let mut file = SettingsFile::load(path.clone());
    let toolbox = file.widget_opened("toolbox", "large");
    let ping = file.widget_opened("ping", "large");
    file.widget_stretched(
        &toolbox,
        Extent {
            width: 376,
            height: 640,
        },
        TOOLBOX_LARGE,
    );
    file.widget_stretched(
        &ping,
        Extent {
            width: 500,
            height: 520,
        },
        Extent {
            width: 480,
            height: 420,
        },
    );
    file.save().unwrap();

    let mut reloaded = SettingsFile::load(path);

    assert_eq!(
        reloaded.widget(&toolbox).unwrap().extent,
        Some(Extent {
            width: 376,
            height: 640
        })
    );
    // Choosing small, medium or large starts from that size's own shape.
    reloaded.widget_resized(&ping, "small");
    assert_eq!(reloaded.widget(&ping).unwrap().extent, None);
}

/// The Toolbox's large size as designed.
const TOOLBOX_LARGE: Extent = Extent {
    width: 376,
    height: 608,
};

#[test]
fn a_widget_shown_at_its_own_size_keeps_no_size_of_its_own() {
    let mut file = SettingsFile::load(fresh_path("not-stretched"));
    let toolbox = file.widget_opened("toolbox", "large");
    file.widget_stretched(
        &toolbox,
        Extent {
            width: 420,
            height: 700,
        },
        TOOLBOX_LARGE,
    );

    // Showing the window at its design size, or dragging it back to it, is
    // not a size of its own: a later version's design size is then used.
    file.widget_stretched(&toolbox, TOOLBOX_LARGE, TOOLBOX_LARGE);

    assert_eq!(file.widget(&toolbox).unwrap().extent, None);
}

#[test]
fn opening_a_tool_that_is_already_open_gives_back_its_widget() {
    let mut file = SettingsFile::load(fresh_path("already-open"));
    let (ping, new) = file.open_tool("ping", "large");
    assert!(new);

    let (again, new_again) = file.open_tool("ping", "small");

    assert_eq!(again, ping);
    assert!(!new_again);
    assert_eq!(file.settings().widgets.len(), 1);
    assert_eq!(file.settings().widgets[0].size, "large");
}

#[test]
fn a_closed_widget_is_not_remembered() {
    let path = fresh_path("closed");
    let mut file = SettingsFile::load(path.clone());
    let ping = file.widget_opened("ping", "large");
    let dns = file.widget_opened("dns", "large");
    file.widget_closed(&ping);
    file.save().unwrap();

    let reloaded = SettingsFile::load(path);

    let ids: Vec<_> = reloaded
        .settings()
        .widgets
        .iter()
        .map(|w| w.id.clone())
        .collect();
    assert_eq!(ids, vec![dns]);
}

#[test]
fn theme_override_and_restore_switch_are_remembered() {
    let path = fresh_path("choices");
    let mut file = SettingsFile::load(path.clone());
    file.set_theme(ThemeChoice::Dark);
    file.set_restore_at_sign_in(false);
    file.save().unwrap();

    let reloaded = SettingsFile::load(path);

    assert_eq!(reloaded.settings().theme, ThemeChoice::Dark);
    assert!(!reloaded.settings().restore_at_sign_in);
}

#[test]
fn an_unreadable_file_gives_the_defaults() {
    let path = fresh_path("unreadable");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "{ not json").unwrap();

    let file = SettingsFile::load(path);

    assert_eq!(file.settings().theme, ThemeChoice::System);
    assert!(file.settings().widgets.is_empty());
}
