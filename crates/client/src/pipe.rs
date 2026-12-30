//! The service's named pipe, checked to be the service's: another program
//! could make a pipe of that name while the service isn't running.

use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, IntoRawHandle};
use std::time::Duration;

use tokio::net::windows::named_pipe::NamedPipeClient;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{GetSecurityInfo, SE_KERNEL_OBJECT};
use windows::Win32::Security::{
    EqualSid, GetTokenInformation, IsWellKnownSid, OWNER_SECURITY_INFORMATION,
    PSECURITY_DESCRIPTOR, PSID, TOKEN_QUERY, TOKEN_USER, TokenUser, WinBuiltinAdministratorsSid,
    WinLocalSystemSid,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// Windows' ERROR_PIPE_BUSY: every pipe instance is taken; retry shortly.
const ERROR_PIPE_BUSY: i32 = 231;
/// Windows' SECURITY_IMPERSONATION: the service may act as this app's
/// user, and so reaches files with the user's rights rather than its own.
const SECURITY_IMPERSONATION: u32 = 0x0002_0000;
/// Reading and writing, without creating instances of the pipe, which the
/// service lets no app do.
const READ_AND_WRITE: u32 = 0x0012_019b;
const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;

pub(crate) async fn open(endpoint: &str) -> io::Result<NamedPipeClient> {
    let mut attempts = 0;
    let file = loop {
        match std::fs::OpenOptions::new()
            .access_mode(READ_AND_WRITE)
            .custom_flags(FILE_FLAG_OVERLAPPED)
            .security_qos_flags(SECURITY_IMPERSONATION)
            .open(endpoint)
        {
            Ok(file) => break file,
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && attempts < 20 => {
                attempts += 1;
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Err(e) => return Err(e),
        }
    };
    // Before anything is said: the service can act as this user only once
    // it has read something.
    if !is_the_services(HANDLE(file.as_raw_handle()))? {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "another program is posing as the MaTools Service",
        ));
    }
    // SAFETY: an open pipe, opened for overlapped use, handed over.
    unsafe { NamedPipeClient::from_raw_handle(file.into_raw_handle()) }
}

/// Whether Windows or an administrator made the pipe, or this same user (a
/// development build). Nobody can make one in another's name.
fn is_the_services(pipe: HANDLE) -> io::Result<bool> {
    let mut owner = PSID::default();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `owner` points into `descriptor`, freed once it was compared.
    unsafe {
        GetSecurityInfo(
            pipe,
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            None,
            None,
            Some(&mut descriptor),
        )
        .ok()?;
        let known = IsWellKnownSid(owner, WinLocalSystemSid).as_bool()
            || IsWellKnownSid(owner, WinBuiltinAdministratorsSid).as_bool();
        let ours = known || is_me(owner).unwrap_or(false);
        LocalFree(Some(HLOCAL(descriptor.0)));
        Ok(ours)
    }
}

/// Whether `sid` is this process's user.
///
/// # Safety
/// `sid` must point to a valid SID.
unsafe fn is_me(sid: PSID) -> io::Result<bool> {
    let mut token = HANDLE::default();
    // A TOKEN_USER and the longest SID there is, aligned.
    let mut buffer = [0u64; 32];
    let mut length = 0;
    // SAFETY: the token is closed below; `buffer` is as long as said.
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let read = GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            size_of_val(&buffer) as u32,
            &mut length,
        );
        let _ = CloseHandle(token);
        read?;
        let me = &*(buffer.as_ptr() as *const TOKEN_USER);
        Ok(EqualSid(sid, me.User.Sid).is_ok())
    }
}
