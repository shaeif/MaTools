//! Reading the Windows accent colour and keeping widgets on a screen.

use matools_desktop::{Accent, Area, Position, on_screen};

/// The `AccentPalette` Windows 11 stores for its default blue accent.
const DEFAULT_BLUE: [u8; 32] = [
    0x99, 0xeb, 0xff, 0x00, 0x4c, 0xc2, 0xff, 0x00, 0x00, 0x91, 0xf8, 0x00, 0x00, 0x78, 0xd4, 0x00,
    0x00, 0x67, 0xc0, 0x00, 0x00, 0x3e, 0x92, 0x00, 0x00, 0x1a, 0x68, 0x00, 0xf7, 0x63, 0x0c, 0x00,
];

#[test]
fn the_accent_palette_gives_the_shades_for_light_and_dark_widgets() {
    let accent = Accent::from_palette(&DEFAULT_BLUE).expect("a full palette");

    assert_eq!(
        accent,
        Accent {
            light: "#0067c0".into(),
            light_text: "#003e92".into(),
            dark: "#4cc2ff".into(),
            dark_text: "#99ebff".into(),
        }
    );
}

#[test]
fn a_short_palette_gives_no_accent() {
    assert_eq!(Accent::from_palette(&DEFAULT_BLUE[..20]), None);
}

const LAPTOP: Area = Area {
    x: 0,
    y: 0,
    width: 1920,
    height: 1080,
};
const DOCKED_LEFT: Area = Area {
    x: -2560,
    y: 0,
    width: 2560,
    height: 1440,
};

#[test]
fn a_widget_on_any_screen_is_on_screen() {
    assert!(on_screen(Position { x: 100, y: 100 }, &[LAPTOP]));
    assert!(on_screen(
        Position { x: -1000, y: 500 },
        &[LAPTOP, DOCKED_LEFT]
    ));
}

#[test]
fn a_widget_left_on_an_unplugged_screen_is_off_screen() {
    assert!(!on_screen(Position { x: -1000, y: 500 }, &[LAPTOP]));
    assert!(
        !on_screen(Position { x: 1915, y: 100 }, &[LAPTOP]),
        "title bar must be reachable"
    );
}
