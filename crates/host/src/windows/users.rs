//! Acting as a signed-in user: their access token, taken from the app
//! connected on the pipe or from the console session.

use std::io;
use std::os::windows::io::RawHandle;
use std::path::PathBuf;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{
    DuplicateTokenEx, GetTokenInformation, RevertToSelf, SecurityImpersonation, TOKEN_DUPLICATE,
    TOKEN_IMPERSONATE, TOKEN_QUERY, TOKEN_USER, TokenImpersonation, TokenUser,
};
use windows::Win32::System::Pipes::{GetNamedPipeClientProcessId, ImpersonateNamedPipeClient};
use windows::Win32::System::RemoteDesktop::{WTSGetActiveConsoleSessionId, WTSQueryUserToken};
use windows::Win32::System::Threading::{
    GetCurrentThread, OpenProcess, OpenThreadToken, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, SetThreadToken,
};
use windows::core::PWSTR;

use super::WindowsHost;
use crate::users::{User, Users};

/// An impersonation token, closed when dropped.
pub(crate) struct Token(HANDLE);

// SAFETY: a token handle may be used and closed from any thread.
unsafe impl Send for Token {}
// SAFETY: as above; the handle is only read.
unsafe impl Sync for Token {}

impl Drop for Token {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and not used after this.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

impl Token {
    /// Makes this thread act as the token's user until the guard drops.
    pub(crate) fn impersonate(&self) -> io::Result<Impersonating> {
        // SAFETY: `self.0` is a valid impersonation token.
        unsafe { SetThreadToken(None, Some(self.0)) }.map_err(io::Error::other)?;
        Ok(Impersonating)
    }
}

/// While alive, this thread acts as a user.
pub(crate) struct Impersonating;

impl Drop for Impersonating {
    fn drop(&mut self) {
        // SAFETY: plain call. Carrying on as the user after this failed
        // would mix up whose rights apply, so stop instead.
        if unsafe { RevertToSelf() }.is_err() {
            std::process::abort();
        }
    }
}

/// The user of the app connected at the server end `pipe` of a named pipe.
/// Call it only after reading from the pipe. Fails unless the app allowed
/// the service to act as its user (it connects with the impersonation
/// level).
pub fn pipe_client(pipe: RawHandle) -> io::Result<User> {
    let mut thread_token = HANDLE::default();
    // SAFETY: `pipe` is the server end of a connected pipe; the thread acts
    // as the client only between these two calls, and always reverts.
    unsafe {
        ImpersonateNamedPipeClient(HANDLE(pipe)).map_err(io::Error::other)?;
        let opened = OpenThreadToken(
            GetCurrentThread(),
            TOKEN_QUERY | TOKEN_DUPLICATE | TOKEN_IMPERSONATE,
            true,
            &mut thread_token,
        );
        if RevertToSelf().is_err() {
            std::process::abort();
        }
        opened.map_err(io::Error::other)?;
    }
    let thread_token = Token(thread_token);
    user_from(&thread_token)
}

/// The program at the other end of the server end `pipe` of a named pipe.
pub fn pipe_client_program(pipe: RawHandle) -> io::Result<PathBuf> {
    let mut process_id = 0;
    // SAFETY: `pipe` is a valid pipe handle; `process_id` outlives the call.
    unsafe { GetNamedPipeClientProcessId(HANDLE(pipe), &mut process_id) }
        .map_err(io::Error::other)?;
    // SAFETY: plain call; the handle is closed below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id) }
        .map_err(io::Error::other)?;
    let mut buffer = vec![0u16; 32_768];
    let mut length = buffer.len() as u32;
    // SAFETY: `buffer` holds `length` characters.
    let named = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
    };
    // SAFETY: opened above, not used after this.
    let _ = unsafe { CloseHandle(process) };
    named.map_err(io::Error::other)?;
    Ok(PathBuf::from(String::from_utf16_lossy(
        &buffer[..length as usize],
    )))
}

/// A [`User`] acting with a copy of `token` (an impersonation token, so it
/// can be put on a thread).
fn user_from(token: &Token) -> io::Result<User> {
    let sid = sid_of(token)?;
    let mut copy = HANDLE::default();
    // SAFETY: `token` is valid; `copy` receives a new handle owned below.
    unsafe {
        DuplicateTokenEx(
            token.0,
            TOKEN_QUERY | TOKEN_IMPERSONATE,
            None,
            SecurityImpersonation,
            TokenImpersonation,
            &mut copy,
        )
    }
    .map_err(io::Error::other)?;
    Ok(User::with_token(sid, Token(copy)))
}

/// The token's user, as `S-1-5-21-…`.
fn sid_of(token: &Token) -> io::Result<String> {
    let mut needed = 0;
    // SAFETY: asks for the size only.
    let _ = unsafe { GetTokenInformation(token.0, TokenUser, None, 0, &mut needed) };
    let mut buffer = vec![0u64; (needed as usize).div_ceil(8)];
    // SAFETY: `buffer` holds `needed` bytes, aligned for TOKEN_USER.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            needed,
            &mut needed,
        )
    }
    .map_err(io::Error::other)?;
    // SAFETY: filled in as a TOKEN_USER above.
    let user = unsafe { &*(buffer.as_ptr() as *const TOKEN_USER) };
    let mut text = PWSTR::null();
    // SAFETY: the SID lives in `buffer`; `text` is freed below.
    unsafe { ConvertSidToStringSidW(user.User.Sid, &mut text) }.map_err(io::Error::other)?;
    // SAFETY: a NUL-terminated string made by the call above.
    let sid = unsafe { text.to_string() }.map_err(io::Error::other);
    // SAFETY: allocated by ConvertSidToStringSidW; not used after this.
    unsafe { LocalFree(Some(HLOCAL(text.0.cast()))) };
    sid
}

impl Users for WindowsHost {
    fn signed_in_user(&self, sid: &str) -> Option<User> {
        // SAFETY: plain call.
        let session = unsafe { WTSGetActiveConsoleSessionId() };
        if session == u32::MAX {
            return None;
        }
        let mut primary = HANDLE::default();
        // SAFETY: `primary` receives a token handle owned below. Only the
        // service (LocalSystem) may ask.
        unsafe { WTSQueryUserToken(session, &mut primary) }.ok()?;
        let primary = Token(primary);
        let user = user_from(&primary).ok()?;
        (user.sid() == sid).then_some(user)
    }
}

#[cfg(test)]
mod tests {
    use std::os::windows::io::AsRawHandle;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::windows::named_pipe::{ClientOptions, ServerOptions};

    use super::*;
    use crate::users::acting_user;

    /// Windows' SECURITY_IDENTIFICATION and SECURITY_IMPERSONATION.
    const IDENTIFICATION: u32 = 0x0001_0000;
    const IMPERSONATION: u32 = 0x0002_0000;

    /// Connects a client with `qos` and returns the server end, after one
    /// byte has been read from it.
    async fn connected(name: &str, qos: u32) -> tokio::net::windows::named_pipe::NamedPipeServer {
        let mut server = ServerOptions::new()
            .first_pipe_instance(true)
            .create(name)
            .unwrap();
        let mut client = ClientOptions::new()
            .security_qos_flags(qos)
            .open(name)
            .unwrap();
        server.connect().await.unwrap();
        client.write_all(b"x").await.unwrap();
        let mut byte = [0u8; 1];
        server.read_exact(&mut byte).await.unwrap();
        std::mem::forget(client);
        server
    }

    #[tokio::test]
    async fn the_service_acts_as_a_pipe_client_only_if_it_allowed_it() {
        let id = std::process::id();
        let allowed = connected(&format!(r"\\.\pipe\matools-act-{id}"), IMPERSONATION).await;
        let refused = connected(&format!(r"\\.\pipe\matools-id-{id}"), IDENTIFICATION).await;

        let user = pipe_client(allowed.as_raw_handle()).unwrap();
        let program = pipe_client_program(allowed.as_raw_handle()).unwrap();

        assert!(user.sid().starts_with("S-1-5-"), "{}", user.sid());
        assert_eq!(user.act(acting_user).unwrap().as_deref(), Some(user.sid()));
        assert_eq!(acting_user(), None, "back to the service afterwards");
        assert_eq!(
            program.canonicalize().unwrap(),
            std::env::current_exe().unwrap().canonicalize().unwrap()
        );
        assert!(pipe_client(refused.as_raw_handle()).is_err());
    }
}
