//! Which widgets the desktop app opens when it starts.

use matools_desktop::{Launch, OpenWidget, SettingsFile, launch_from_args};

#[test]
fn started_by_windows_at_sign_in_only_with_the_autostarted_argument() {
    let args = |list: &[&str]| list.iter().map(|a| a.to_string()).collect::<Vec<_>>();

    assert_eq!(
        launch_from_args(args(&["matools.exe", "--autostarted"])),
        Launch::AtSignIn
    );
    assert_eq!(launch_from_args(args(&["matools.exe"])), Launch::ByUser);
}

/// A settings file in a fresh folder, with these tools open.
fn saved(name: &str, restore: bool, tools: &[&str]) -> SettingsFile {
    let dir = std::env::temp_dir().join(format!(
        "matools-desktop-start-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let mut file = SettingsFile::load(dir.join("desktop.json"));
    file.set_restore_at_sign_in(restore);
    for tool in tools {
        file.widget_opened(tool, "large");
    }
    file
}

fn tools(widgets: &[OpenWidget]) -> Vec<&str> {
    widgets.iter().map(|w| w.tool.as_str()).collect()
}

#[test]
fn at_sign_in_the_saved_widgets_come_back() {
    let mut file = saved("sign-in", true, &["ping", "dhcp"]);

    let open = file.widgets_at_start(Launch::AtSignIn);

    assert_eq!(open, file.settings().widgets);
    assert_eq!(tools(&open), vec!["ping", "dhcp"]);
}

#[test]
fn at_sign_in_nothing_opens_when_restore_is_off() {
    let mut file = saved("restore-off", false, &["ping"]);

    assert!(file.widgets_at_start(Launch::AtSignIn).is_empty());
}

#[test]
fn started_by_hand_the_saved_widgets_come_back_with_the_toolbox() {
    let mut file = saved("by-hand", false, &["ping"]);

    let open = file.widgets_at_start(Launch::ByUser);

    assert_eq!(tools(&open), vec!["ping", "toolbox"]);
    assert_eq!(open[1].size, "large");
    assert_eq!(
        file.settings().widgets,
        open,
        "the Toolbox is remembered too"
    );
}

#[test]
fn started_by_hand_an_open_toolbox_is_not_doubled() {
    let mut file = saved("toolbox-open", true, &["toolbox", "ping"]);

    let open = file.widgets_at_start(Launch::ByUser);

    assert_eq!(tools(&open), vec!["toolbox", "ping"]);
}
