//! Whether the widgets are in view or behind other apps, and bringing them
//! forward. A click on the tray icon hides widgets only when they are in
//! view: hiding ones the user can't see would look like nothing happened.

use crate::Rect;

/// A window on the screen, as far as covering widgets goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Seen {
    Widget(Rect),
    /// Another app's window that can be in front of a widget.
    Other(Rect),
}

/// Whether another app's window lies over any widget. `front_to_back` is
/// every window on the screen, the frontmost first.
pub(crate) fn any_covered(front_to_back: &[Seen]) -> bool {
    front_to_back.iter().enumerate().any(|(at, seen)| {
        let Seen::Widget(widget) = seen else {
            return false;
        };
        front_to_back[..at]
            .iter()
            .any(|above| matches!(above, Seen::Other(other) if other.overlaps(widget)))
    })
}

#[cfg(windows)]
pub use on_windows::{bring_forward, in_view};

#[cfg(windows)]
mod on_windows {
    use std::ffi::c_void;

    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GWL_EXSTYLE, GetWindowLongW, GetWindowThreadProcessId, HWND_TOP, IsIconic,
        IsWindowVisible, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos, WS_EX_TOPMOST,
        WS_EX_TRANSPARENT,
    };
    use windows_sys::core::BOOL;

    use super::{Seen, any_covered};
    use crate::Rect;

    /// Every top-level window, the frontmost first.
    fn front_to_back() -> Vec<HWND> {
        unsafe extern "system" fn add(window: HWND, list: LPARAM) -> BOOL {
            // SAFETY: `list` is the vector passed to EnumWindows below.
            unsafe { (*(list as *mut Vec<HWND>)).push(window) };
            1
        }
        let mut windows: Vec<HWND> = Vec::new();
        // SAFETY: `add` only uses `windows` during this call.
        unsafe { EnumWindows(Some(add), &raw mut windows as LPARAM) };
        windows
    }

    fn attribute<T: Copy>(window: HWND, attribute: i32, empty: T) -> Option<T> {
        let mut value = empty;
        // SAFETY: `value` has the size passed along; a closed window only fails.
        let result = unsafe {
            DwmGetWindowAttribute(
                window,
                attribute as u32,
                (&raw mut value).cast::<c_void>(),
                size_of::<T>() as u32,
            )
        };
        (result == 0).then_some(value)
    }

    /// Whether the window is drawn: open, not minimized, and not kept
    /// hidden by Windows (a suspended app, another virtual desktop).
    fn drawn(window: HWND) -> bool {
        // SAFETY: plain queries; a closed window only gives "no".
        let open = unsafe { IsWindowVisible(window) != 0 && IsIconic(window) == 0 };
        open && attribute(window, DWMWA_CLOAKED, 0u32).unwrap_or(0) == 0
    }

    /// The part of the window you can see, without its shadow.
    fn rect(window: HWND) -> Option<Rect> {
        let empty = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let r = attribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, empty)?;
        (r.right > r.left && r.bottom > r.top).then(|| Rect {
            x: r.left,
            y: r.top,
            width: (r.right - r.left) as u32,
            height: (r.bottom - r.top) as u32,
        })
    }

    /// Whether this is another app's window that a widget can come in front
    /// of. Always-on-top windows (the taskbar, the tray's own pop-up, screen
    /// overlays) stay above whatever is done, so they don't count.
    fn other_app(window: HWND) -> bool {
        let mut process = 0;
        // SAFETY: plain queries; `process` is written to during the call.
        let style = unsafe {
            GetWindowThreadProcessId(window, &mut process);
            GetWindowLongW(window, GWL_EXSTYLE) as u32
        };
        // SAFETY: always succeeds.
        process != unsafe { GetCurrentProcessId() }
            && style & (WS_EX_TOPMOST | WS_EX_TRANSPARENT) == 0
    }

    /// Whether the user can see these widget windows: at least one is open,
    /// and no other app's window lies over any of them.
    pub fn in_view(widgets: &[isize]) -> bool {
        let mut seen = Vec::new();
        let mut shown = false;
        for window in front_to_back() {
            let widget = widgets.contains(&(window as isize));
            if !drawn(window) {
                // SAFETY: a plain query.
                if widget && unsafe { IsWindowVisible(window) } != 0 {
                    // Open, but minimized or on another virtual desktop.
                    return false;
                }
                continue;
            }
            shown |= widget;
            if !widget && !other_app(window) {
                continue;
            }
            if let Some(rect) = rect(window) {
                seen.push(if widget {
                    Seen::Widget(rect)
                } else {
                    Seen::Other(rect)
                });
            }
        }
        shown && !any_covered(&seen)
    }

    /// Puts these widget windows in front of other apps' windows, keeping
    /// their own order. `focus` is given the frontmost one first: Windows
    /// lets only the app in use change what is in front.
    pub fn bring_forward(widgets: &[isize], focus: impl FnOnce(isize)) {
        let ordered: Vec<HWND> = front_to_back()
            .into_iter()
            .filter(|window| widgets.contains(&(*window as isize)))
            .collect();
        let Some(front) = ordered.first() else {
            return;
        };
        focus(*front as isize);
        for window in ordered.iter().rev() {
            // SAFETY: only changes the order; a closed window only fails.
            unsafe {
                SetWindowPos(
                    *window,
                    HWND_TOP,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    const TOOLBOX: Seen = Seen::Widget(Rect {
        x: 1500,
        y: 400,
        width: 376,
        height: 608,
    });

    #[test]
    fn a_widget_behind_a_full_screen_app_is_covered() {
        let browser = Seen::Other(rect(0, 0, 1920, 1040));
        assert!(any_covered(&[browser, TOOLBOX]));
        assert!(!any_covered(&[TOOLBOX, browser]));
    }

    #[test]
    fn a_window_beside_the_widgets_does_not_cover_them() {
        let notepad = Seen::Other(rect(100, 100, 1400, 800));
        assert!(!any_covered(&[notepad, TOOLBOX]));
    }

    #[test]
    fn one_covered_widget_is_enough() {
        let notepad = Seen::Other(rect(100, 100, 800, 800));
        let ping = Seen::Widget(rect(200, 200, 376, 300));
        assert!(any_covered(&[TOOLBOX, notepad, ping]));
    }

    #[test]
    fn widgets_over_each_other_are_not_covered() {
        let ping = Seen::Widget(rect(1500, 400, 376, 300));
        assert!(!any_covered(&[ping, TOOLBOX]));
        assert!(!any_covered(&[]));
    }
}
