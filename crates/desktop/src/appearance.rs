//! The Windows accent colour, and keeping restored widgets on a screen.

use serde::Serialize;

use crate::Position;

/// The accent shades widgets use, as `#rrggbb`. Mirrors `Accent` in
/// `app/src/lib/window/widget-window.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Accent {
    /// Buttons and highlights on light widgets.
    pub light: String,
    /// Accent-coloured text on light widgets.
    pub light_text: String,
    /// Buttons and highlights on dark widgets.
    pub dark: String,
    /// Accent-coloured text on dark widgets.
    pub dark_text: String,
}

impl Accent {
    /// Reads Windows' `AccentPalette` registry value: eight colours of four
    /// bytes (red, green, blue, unused), from lightest to darkest around the
    /// accent itself (light 3, 2, 1, accent, dark 1, 2, 3, unused).
    pub fn from_palette(palette: &[u8]) -> Option<Accent> {
        if palette.len() < 28 {
            return None;
        }
        let shade = |index: usize| {
            let rgb = &palette[index * 4..index * 4 + 3];
            format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
        };
        Some(Accent {
            light: shade(4),
            light_text: shade(5),
            dark: shade(1),
            dark_text: shade(0),
        })
    }

    /// The current Windows accent, or `None` outside Windows or if it
    /// cannot be read (widgets then use the design's blue).
    pub fn current() -> Option<Accent> {
        #[cfg(windows)]
        {
            crate::windows::accent_palette().and_then(|bytes| Accent::from_palette(&bytes))
        }
        #[cfg(not(windows))]
        {
            None
        }
    }
}

/// A screen's usable area, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Whether a widget placed at `position` can still be grabbed by its title
/// bar on one of these screens. Used before restoring a widget whose screen
/// may have been unplugged since.
pub fn on_screen(position: Position, screens: &[Area]) -> bool {
    // A point inside the title bar, a little in from the corner.
    const GRIP: i64 = 24;
    let (x, y) = (
        i64::from(position.x) + GRIP,
        i64::from(position.y) + GRIP / 2,
    );
    screens.iter().any(|s| {
        let (left, top) = (i64::from(s.x), i64::from(s.y));
        x >= left && x < left + i64::from(s.width) && y >= top && y < top + i64::from(s.height)
    })
}
