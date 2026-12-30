//! Acting as a signed-in user: their access token, taken from the app
//! connected on the pipe or from the console session.

use std::io;
use std::os::windows::io::RawHandle;
use std::path::PathBuf;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::NetworkManagement::NetManagement::{
    LOCALGROUP_MEMBERS_INFO_0, MAX_PREFERRED_LENGTH, NetApiBufferFree, NetLocalGroupGetMembers,
};
use windows::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSidToSidW};
use windows::Win32::Security::{
    DuplicateTokenEx, GetTokenInformation, LookupAccountSidW, PSID, RevertToSelf, SID_NAME_USE,
    SecurityImpersonation, TOKEN_DUPLICATE, TOKEN_GROUPS, TOKEN_IMPERSONATE, TOKEN_QUERY,
    TOKEN_USER, TokenGroups, TokenImpersonation, TokenUser,
};
use windows::Win32::System::Pipes::{GetNamedPipeClientProcessId, ImpersonateNamedPipeClient};
use windows::Win32::System::RemoteDesktop::{WTSGetActiveConsoleSessionId, WTSQueryUserToken};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, OpenProcess, OpenProcessToken, OpenThreadToken,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    SetThreadToken,
};
use windows::core::{PCWSTR, PWSTR};

use super::WindowsHost;
use crate::users::{Rights, User, Users};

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
    // SAFETY: the SID lives in `buffer`, which outlives the call.
    unsafe { sid_text(user.User.Sid) }
}

/// Whether this process is Windows itself (the installed service).
pub(super) fn running_as_system() -> io::Result<bool> {
    let mut token = HANDLE::default();
    // SAFETY: `token` receives a handle owned below.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }
        .map_err(io::Error::other)?;
    Ok(sid_of(&Token(token))? == SYSTEM)
}

/// A SID as `S-1-…`.
///
/// # Safety
/// `sid` must point to a valid SID.
pub(super) unsafe fn sid_text(sid: PSID) -> io::Result<String> {
    let mut text = PWSTR::null();
    // SAFETY: `sid` is valid (see above); `text` is freed below.
    unsafe { ConvertSidToStringSidW(sid, &mut text) }.map_err(io::Error::other)?;
    // SAFETY: a NUL-terminated string made by the call above.
    let sid = unsafe { text.to_string() }.map_err(io::Error::other);
    // SAFETY: allocated by ConvertSidToStringSidW; not used after this.
    unsafe { LocalFree(Some(HLOCAL(text.0.cast()))) };
    sid
}

/// The built-in Administrators group.
pub(super) const ADMINISTRATORS: &str = "S-1-5-32-544";
/// Windows itself, which the service runs as.
pub(super) const SYSTEM: &str = "S-1-5-18";
/// The built-in Network Configuration Operators group: members may change
/// network settings without being administrators.
const NETWORK_OPERATORS: &str = "S-1-5-32-556";
/// A group in a token that counts for access (not deny-only).
const SE_GROUP_ENABLED: u32 = 0x4;

/// The groups in `token`, as SIDs with whether each is enabled. An
/// administrator working without elevation (UAC) has Administrators in
/// their token, but not enabled: only for denying access.
fn token_groups(token: &Token) -> io::Result<Vec<(String, bool)>> {
    let mut needed = 0;
    // SAFETY: asks for the size only.
    let _ = unsafe { GetTokenInformation(token.0, TokenGroups, None, 0, &mut needed) };
    let mut buffer = vec![0u64; (needed as usize).div_ceil(8)];
    // SAFETY: `buffer` holds `needed` bytes, aligned for TOKEN_GROUPS.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenGroups,
            Some(buffer.as_mut_ptr().cast()),
            needed,
            &mut needed,
        )
    }
    .map_err(io::Error::other)?;
    // SAFETY: filled in as a TOKEN_GROUPS above; `Groups` holds `GroupCount`
    // entries, all inside `buffer`.
    let groups = unsafe {
        let groups = &*(buffer.as_ptr() as *const TOKEN_GROUPS);
        std::slice::from_raw_parts(groups.Groups.as_ptr(), groups.GroupCount as usize)
    };
    groups
        .iter()
        // SAFETY: each SID lives in `buffer`.
        .map(|group| {
            let sid = unsafe { sid_text(group.Sid) }?;
            Ok((sid, group.Attributes & SE_GROUP_ENABLED != 0))
        })
        .collect()
}

/// The members of a built-in local group (by its SID, as its name differs
/// by language), as SIDs: the PC's own list, read now, so a member added
/// after signing in counts at once.
fn local_group_members(group: &str) -> io::Result<Vec<String>> {
    let name = group_name(group)?;
    let mut buffer: *mut u8 = std::ptr::null_mut();
    let (mut read, mut total) = (0u32, 0u32);
    // SAFETY: `name` is NUL-terminated; `buffer` is freed below.
    let status = unsafe {
        NetLocalGroupGetMembers(
            PCWSTR::null(),
            PCWSTR(name.as_ptr()),
            0,
            &mut buffer,
            MAX_PREFERRED_LENGTH,
            &mut read,
            &mut total,
            None,
        )
    };
    if status != 0 {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    if buffer.is_null() {
        // An empty group comes back without a buffer.
        return Ok(Vec::new());
    }
    // SAFETY: the call filled `buffer` with `read` level-0 entries.
    let members = unsafe {
        std::slice::from_raw_parts(buffer as *const LOCALGROUP_MEMBERS_INFO_0, read as usize)
    }
    .iter()
    // SAFETY: each SID lives in `buffer`, freed only after this.
    .filter_map(|member| unsafe { sid_text(member.lgrmi0_sid) }.ok())
    .collect();
    // SAFETY: allocated by NetLocalGroupGetMembers; not used after this.
    unsafe { NetApiBufferFree(Some(buffer.cast())) };
    Ok(members)
}

/// The name of the local group with this SID on this PC, NUL-terminated.
fn group_name(group: &str) -> io::Result<Vec<u16>> {
    let text: Vec<u16> = group.encode_utf16().chain([0]).collect();
    let mut sid = PSID::default();
    // SAFETY: `text` is NUL-terminated; `sid` is freed below.
    unsafe { ConvertStringSidToSidW(PCWSTR(text.as_ptr()), &mut sid) }.map_err(io::Error::other)?;
    let mut name = vec![0u16; 256];
    let mut domain = vec![0u16; 256];
    let (mut name_len, mut domain_len) = (name.len() as u32, domain.len() as u32);
    let mut kind = SID_NAME_USE::default();
    // SAFETY: both buffers hold the lengths given.
    let found = unsafe {
        LookupAccountSidW(
            PCWSTR::null(),
            sid,
            Some(PWSTR(name.as_mut_ptr())),
            &mut name_len,
            Some(PWSTR(domain.as_mut_ptr())),
            &mut domain_len,
            &mut kind,
        )
    };
    // SAFETY: allocated by ConvertStringSidToSidW; not used after this.
    unsafe { LocalFree(Some(HLOCAL(sid.0))) };
    found.map_err(io::Error::other)?;
    name.truncate(name_len as usize);
    name.push(0);
    Ok(name)
}

/// What an account may change, from its token's groups and the PC's own
/// group lists (`members_of`).
fn rights_from(
    sid: &str,
    groups: &[(String, bool)],
    members_of: impl Fn(&str) -> Vec<String>,
) -> Rights {
    // Present at all, also deny-only: an administrator not elevated.
    let administrator = groups.iter().any(|(group, _)| group == ADMINISTRATORS)
        || members_of(ADMINISTRATORS)
            .iter()
            .any(|member| member == sid);
    if administrator {
        return Rights::Administrator;
    }
    let approved = groups
        .iter()
        .any(|(group, enabled)| group == NETWORK_OPERATORS && *enabled)
        || members_of(NETWORK_OPERATORS)
            .iter()
            .any(|member| member == sid);
    if approved {
        Rights::Approved
    } else {
        Rights::ReadOnly
    }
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

    fn asks_permission(&self) -> bool {
        self.asks
    }

    fn rights(&self, user: &User) -> Rights {
        let groups = match user.token().map(token_groups) {
            Some(Ok(groups)) => groups,
            Some(Err(error)) => {
                tracing::warn!(%error, "could not read the groups of the user's token");
                Vec::new()
            }
            None => Vec::new(),
        };
        rights_from(user.sid(), &groups, |group| {
            local_group_members(group).unwrap_or_else(|error| {
                tracing::warn!(%error, group, "could not read a local group's members");
                Vec::new()
            })
        })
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
    #[tokio::test]
    async fn a_pipe_clients_rights_come_from_its_tokens_groups() {
        let id = std::process::id();
        let pipe = connected(&format!(r"\\.\pipe\matools-rights-{id}"), IMPERSONATION).await;
        let user = pipe_client(pipe.as_raw_handle()).unwrap();

        let groups = token_groups(user.token().unwrap()).unwrap();

        // Every signed-in token holds Everyone, enabled.
        assert!(
            groups.contains(&("S-1-1-0".to_string(), true)),
            "{groups:?}"
        );
        let in_administrators = groups.iter().any(|(group, _)| group == ADMINISTRATORS);
        assert_eq!(
            WindowsHost::new().rights(&user) == Rights::Administrator,
            in_administrators
        );
    }

    #[test]
    fn the_built_in_groups_are_read_by_sid_whatever_the_language() {
        let operators = local_group_members(NETWORK_OPERATORS).unwrap();
        let administrators = local_group_members(ADMINISTRATORS).unwrap();

        assert!(operators.iter().all(|sid| sid.starts_with("S-1-")));
        assert!(
            !administrators.is_empty(),
            "a PC always has an administrator"
        );
    }

    const ME: &str = "S-1-5-21-1-2-3-1001";

    fn none(_: &str) -> Vec<String> {
        Vec::new()
    }

    #[test]
    fn an_administrator_without_elevation_is_an_administrator() {
        let groups = [(ADMINISTRATORS.to_string(), false)];
        assert_eq!(rights_from(ME, &groups, none), Rights::Administrator);
    }

    #[test]
    fn a_network_configuration_operator_is_approved() {
        let groups = [(NETWORK_OPERATORS.to_string(), true)];
        assert_eq!(rights_from(ME, &groups, none), Rights::Approved);
    }

    #[test]
    fn an_account_added_after_signing_in_counts_at_once() {
        let members = |group: &str| {
            if group == NETWORK_OPERATORS {
                vec![ME.to_string()]
            } else {
                Vec::new()
            }
        };
        assert_eq!(rights_from(ME, &[], members), Rights::Approved);
    }

    #[test]
    fn an_account_in_neither_group_only_reads() {
        let groups = [("S-1-5-32-545".to_string(), true)];
        assert_eq!(rights_from(ME, &groups, none), Rights::ReadOnly);
    }
}
