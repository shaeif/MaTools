//! The little the desktop app needs from Windows directly: the accent
//! palette and starting the MaTools Service. Kept thin; decisions live in
//! the rest of this crate.

use std::io;

use windows_service::service::ServiceAccess;
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RegGetValueW, RegSetKeyValueW,
};

/// Must match `SERVICE_NAME` in `crates/service/src/scm.rs`.
const SERVICE_NAME: &str = "MaToolsService";

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Accent\AccentPalette`.
pub(crate) fn accent_palette() -> Option<Vec<u8>> {
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent");
    let value = wide("AccentPalette");
    let mut buffer = [0u8; 64];
    let mut length = buffer.len() as u32;
    // SAFETY: both names are NUL-terminated UTF-16 and `length` is the size of `buffer`.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_BINARY,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut length,
        )
    };
    (status == 0).then(|| buffer[..length as usize].to_vec())
}

/// Sets `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\MaTools` to
/// `command`, so Windows runs it when this user signs in.
pub(crate) fn set_run_at_sign_in(command: &str) -> io::Result<()> {
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let name = wide("MaTools");
    let data = wide(command);
    // SAFETY: the names are NUL-terminated UTF-16 and `data` is a NUL-terminated
    // UTF-16 string whose byte length is passed alongside it.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            REG_SZ,
            data.as_ptr().cast(),
            (data.len() * 2) as u32,
        )
    };
    if status == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status as i32))
    }
}

/// Whether this process runs from an MSIX package (the Microsoft Store
/// version) rather than from the setup program's install.
pub(crate) fn packaged() -> bool {
    use windows_sys::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
    use windows_sys::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
    let mut length = 0u32;
    // SAFETY: a zero length with a null buffer only asks for the size needed;
    // a process without a package gets APPMODEL_ERROR_NO_PACKAGE instead.
    let status = unsafe { GetCurrentPackageFullName(&mut length, std::ptr::null_mut()) };
    status == ERROR_INSUFFICIENT_BUFFER
}

/// Whether Windows started this packaged app through its startup task
/// (`windows.startupTask` in the package manifest) when the user signed in.
pub(crate) fn started_by_startup_task() -> bool {
    use windows::ApplicationModel::Activation::ActivationKind;
    use windows::ApplicationModel::AppInstance;
    AppInstance::GetActivatedEventArgs()
        .and_then(|args| args.Kind())
        .is_ok_and(|kind| kind == ActivationKind::StartupTask)
}

/// Whether the left mouse button is down right now, as when a widget is
/// still being dragged.
pub(crate) fn left_button_down() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    // SAFETY: GetAsyncKeyState only reads the key state; any key code is valid.
    let state = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) };
    // The high bit is set while the button is down.
    state < 0
}

pub(crate) fn start_service() -> io::Result<()> {
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
        .map_err(io::Error::other)?;
    let service = manager
        .open_service(SERVICE_NAME, ServiceAccess::START)
        .map_err(io::Error::other)?;
    service.start::<&str>(&[]).map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_program_run_outside_a_package_is_not_the_store_version() {
        assert!(!super::packaged());
        assert!(!super::started_by_startup_task());
    }
}
