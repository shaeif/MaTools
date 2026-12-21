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

/// See [`crate::approve_this_account`].
pub(crate) fn approve_this_account() -> io::Result<crate::Approval> {
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_CANCELLED};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, INFINITE, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::Shell::{
        SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
    };

    let group = account_name(crate::NETWORK_OPERATORS, false)?;
    let account = account_name(&this_account_sid()?, true)?;
    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let net = wide(&format!(r"{system_root}\System32\net.exe"));
    let arguments = wide(&crate::approval_arguments(&group, &account));
    let verb = wide("runas");
    // SAFETY: all-zero is a valid SHELLEXECUTEINFOW to fill in.
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
    info.lpVerb = verb.as_ptr();
    info.lpFile = net.as_ptr();
    info.lpParameters = arguments.as_ptr();
    info.nShow = 0; // SW_HIDE: net.exe shows nothing worth a window.
    // SAFETY: the strings outlive the call; `info.hProcess` is closed below.
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(ERROR_CANCELLED as i32) {
            return Ok(crate::Approval::Cancelled);
        }
        return Err(error);
    }
    let mut code = 1u32;
    // SAFETY: `hProcess` is the started command's handle, ours to close.
    unsafe {
        WaitForSingleObject(info.hProcess, INFINITE);
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
    }
    Ok(if code == 0 {
        crate::Approval::Done
    } else {
        crate::Approval::Failed(code)
    })
}

/// The SID of the account this process runs as, as `S-1-…`.
fn this_account_sid() -> io::Result<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LocalFree};
    use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: plain call; `token` is closed below.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut buffer = [0u64; 64];
    let mut needed = 0u32;
    // SAFETY: `buffer` holds 512 bytes, aligned for TOKEN_USER, plenty for
    // a user and their SID.
    let read = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            std::mem::size_of_val(&buffer) as u32,
            &mut needed,
        )
    };
    // SAFETY: opened above, not used after this.
    unsafe { CloseHandle(token) };
    if read == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: filled in as a TOKEN_USER above.
    let user = unsafe { &*(buffer.as_ptr() as *const TOKEN_USER) };
    let mut text: *mut u16 = std::ptr::null_mut();
    // SAFETY: the SID lives in `buffer`; `text` is freed below.
    if unsafe { ConvertSidToStringSidW(user.User.Sid, &mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a NUL-terminated string made by the call above.
    let sid = unsafe { from_wide(text) };
    // SAFETY: allocated by ConvertSidToStringSidW; not used after this.
    unsafe { LocalFree(text.cast()) };
    Ok(sid)
}

/// The name of the account or group with this SID on this PC: `name`, or
/// `DOMAIN\name` with `with_domain`.
fn account_name(sid: &str, with_domain: bool) -> io::Result<String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Authorization::ConvertStringSidToSidW;
    use windows_sys::Win32::Security::{LookupAccountSidW, PSID, SID_NAME_USE};

    let text = wide(sid);
    let mut psid: PSID = std::ptr::null_mut();
    // SAFETY: `text` is NUL-terminated; `psid` is freed below.
    if unsafe { ConvertStringSidToSidW(text.as_ptr(), &mut psid) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut name = [0u16; 256];
    let mut domain = [0u16; 256];
    let (mut name_len, mut domain_len) = (name.len() as u32, domain.len() as u32);
    let mut kind: SID_NAME_USE = 0;
    // SAFETY: both buffers hold the lengths given.
    let found = unsafe {
        LookupAccountSidW(
            std::ptr::null(),
            psid,
            name.as_mut_ptr(),
            &mut name_len,
            domain.as_mut_ptr(),
            &mut domain_len,
            &mut kind,
        )
    };
    let error = io::Error::last_os_error();
    // SAFETY: allocated by ConvertStringSidToSidW; not used after this.
    unsafe { LocalFree(psid) };
    if found == 0 {
        return Err(error);
    }
    let name = String::from_utf16_lossy(&name[..name_len as usize]);
    let domain = String::from_utf16_lossy(&domain[..domain_len as usize]);
    Ok(if with_domain && !domain.is_empty() {
        format!(r"{domain}\{name}")
    } else {
        name
    })
}

/// A NUL-terminated UTF-16 string.
///
/// # Safety
/// `text` must point to a NUL-terminated UTF-16 string.
unsafe fn from_wide(text: *const u16) -> String {
    let mut length = 0;
    // SAFETY: the string ends with a NUL (see above).
    while unsafe { *text.add(length) } != 0 {
        length += 1;
    }
    // SAFETY: `length` characters precede the NUL.
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, length) })
}

#[cfg(test)]
mod approval_tests {
    use super::*;

    #[test]
    fn the_group_and_this_account_are_named_as_on_this_pc() {
        let group = account_name(crate::NETWORK_OPERATORS, false).unwrap();
        let account = account_name(&this_account_sid().unwrap(), true).unwrap();

        assert!(!group.is_empty() && !group.contains('\\'), "{group}");
        assert!(account.contains('\\'), "DOMAIN\\name: {account}");
    }
}
