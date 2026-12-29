//! Windows ending the app: signing out, shutting down, or closing it to
//! update or remove it (`WM_ENDSESSION`).
//!
//! The window library answers that message by closing everything on the
//! spot. When it arrives while a window is already being closed, that is one
//! close inside another, and it crashes. So the message is taken before the
//! library sees it, and the app ends its own way.

use std::io;
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, EnumThreadWindows, GWLP_WNDPROC, GetClassNameW, SetWindowLongPtrW,
    WM_ENDSESSION, WNDPROC,
};
use windows_sys::core::BOOL;

/// The class of tao's own hidden window, the one that acts on the message.
const LIBRARY_WINDOW: &str = "Tao Thread Event Target";

struct Hook {
    then: Box<dyn Fn() + Send + Sync>,
    original: OnceLock<isize>,
}

static HOOK: OnceLock<Hook> = OnceLock::new();

/// Calls `end` when Windows ends the app, in place of the window library.
/// `end` runs on this thread, possibly in the middle of other window work,
/// so it must not touch windows; it is expected to end the process. To call
/// once, on the thread of the event loop.
pub fn on_session_end(end: impl Fn() + Send + Sync + 'static) -> io::Result<()> {
    let window = library_window(LIBRARY_WINDOW)
        .ok_or_else(|| io::Error::other("the window library's own window was not found"))?;
    hook(window, end)
}

fn hook(window: HWND, end: impl Fn() + Send + Sync + 'static) -> io::Result<()> {
    let hook = Hook {
        then: Box::new(end),
        original: OnceLock::new(),
    };
    if HOOK.set(hook).is_err() {
        return Err(io::Error::other("already waiting for the session's end"));
    }
    let ours = on_message as *const () as isize;
    // SAFETY: `window` belongs to this thread, and `on_message` has the
    // signature of a window procedure and lives as long as the program. No
    // message can come between this call and noting the original, as both
    // happen on the thread that receives them.
    let original = unsafe { SetWindowLongPtrW(window, GWLP_WNDPROC, ours) };
    if original == 0 {
        return Err(io::Error::last_os_error());
    }
    let _ = HOOK.get().expect("just set").original.set(original);
    Ok(())
}

unsafe extern "system" fn on_message(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let Some(hook) = HOOK.get() else { return 0 };
    if message == WM_ENDSESSION {
        // `wparam` is 0 when the ending was called off.
        if wparam != 0 {
            (hook.then)();
        }
        return 0;
    }
    let Some(&original) = hook.original.get() else {
        return 0;
    };
    // SAFETY: `original` is the window procedure Windows gave for this window.
    unsafe {
        let original = std::mem::transmute::<isize, WNDPROC>(original);
        CallWindowProcW(original, window, message, wparam, lparam)
    }
}

/// This thread's top-level window of the class `name`.
fn library_window(name: &str) -> Option<HWND> {
    struct Search {
        class: Vec<u16>,
        found: Option<HWND>,
    }
    unsafe extern "system" fn look(window: HWND, search: LPARAM) -> BOOL {
        // SAFETY: `search` is the `Search` passed to `EnumThreadWindows`
        // below, which outlives the call; `buffer` is as long as said.
        let (search, read, buffer) = unsafe {
            let mut buffer = [0u16; 256];
            let read = GetClassNameW(window, buffer.as_mut_ptr(), buffer.len() as i32);
            (&mut *(search as *mut Search), read, buffer)
        };
        if buffer[..read.max(0) as usize] == search.class[..] {
            search.found = Some(window);
            return 0;
        }
        1
    }
    let mut search = Search {
        class: name.encode_utf16().collect(),
        found: None,
    };
    // SAFETY: `look` only uses `search` during this call.
    unsafe {
        EnumThreadWindows(GetCurrentThreadId(), Some(look), &raw mut search as LPARAM);
    }
    search.found
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SendMessageW, WM_APP,
        WNDCLASSW,
    };

    use super::*;

    static ENDED: AtomicUsize = AtomicUsize::new(0);
    static LIBRARY_SAW_END: AtomicUsize = AtomicUsize::new(0);

    /// A window that acts like the library's.
    unsafe extern "system" fn library(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match message {
            WM_ENDSESSION => {
                LIBRARY_SAW_END.fetch_add(1, Ordering::SeqCst);
                0
            }
            WM_APP => 42,
            _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
        }
    }

    #[test]
    fn the_app_ends_its_own_way_and_only_when_the_session_does() {
        let class: Vec<u16> = LIBRARY_WINDOW.encode_utf16().chain(Some(0)).collect();
        assert!(on_session_end(|| {}).is_err(), "no such window yet");
        let window = unsafe {
            let mut description: WNDCLASSW = std::mem::zeroed();
            description.lpfnWndProc = Some(library);
            description.lpszClassName = class.as_ptr();
            assert_ne!(RegisterClassW(&description), 0);
            let null = std::ptr::null_mut();
            CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                null,
                null,
                null,
                null,
            )
        };
        assert!(!window.is_null());

        on_session_end(|| {
            ENDED.fetch_add(1, Ordering::SeqCst);
        })
        .unwrap();

        unsafe {
            assert_eq!(SendMessageW(window, WM_APP, 0, 0), 42, "others pass");
            SendMessageW(window, WM_ENDSESSION, 0, 0);
            assert_eq!(ENDED.load(Ordering::SeqCst), 0, "called off");
            SendMessageW(window, WM_ENDSESSION, 1, 0);
            DestroyWindow(window);
        }
        assert_eq!(ENDED.load(Ordering::SeqCst), 1);
        assert_eq!(LIBRARY_SAW_END.load(Ordering::SeqCst), 0);
    }
}
