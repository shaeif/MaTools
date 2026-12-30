//! Puts a [`Service`] on the local endpoint (named pipe on Windows, Unix
//! socket elsewhere), one task per connected app.
//!
//! Each line an app writes is a [`RequestEnvelope`]; each line written back
//! is a [`ServiceMessage`]. Requests on one connection are answered in order.
//!
//! Who is asking: on Windows each request runs for the signed-in user of the
//! connected app ([`Caller::User`]), taken from the pipe once it has sent
//! something. The installed service also accepts only the MaTools programs
//! next to it ([`Listener::only_apps`]); other programs are disconnected.

use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use matools_protocol::service::Permission;
use matools_protocol::{
    ErrorReply, Event, ReplyEnvelope, RequestEnvelope, ServiceMessage, decode_line, encode_line,
};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::broadcast;
use tokio::task::JoinSet;

use crate::{Caller, Service};

/// How long open connections get to pass on the stopping event.
const STOP_GRACE: Duration = Duration::from_secs(2);

/// How long an account's permission counts for the events it is sent.
const LOOK_UP_AGAIN: Duration = Duration::from_secs(5);

/// The bound local endpoint, waiting for apps to connect.
pub struct Listener {
    inner: platform::Listener,
    /// The programs that may connect, if limited.
    apps: Option<Vec<PathBuf>>,
}

impl Listener {
    /// Claims `endpoint` (normally [`matools_protocol::DEFAULT_ENDPOINT`]),
    /// for any program on this PC.
    pub fn bind(endpoint: &str) -> io::Result<Self> {
        Ok(Listener {
            inner: platform::Listener::bind(endpoint)?,
            apps: None,
        })
    }

    /// Accepts only these programs (full paths); others are disconnected
    /// before they can ask anything.
    pub fn only_apps(self, apps: Vec<PathBuf>) -> Self {
        Listener {
            apps: Some(apps),
            ..self
        }
    }

    fn allows(&self, program: &Path) -> bool {
        let comparable = |path: &Path| path.to_string_lossy().to_lowercase();
        self.apps.as_ref().is_none_or(|apps| {
            apps.iter()
                .any(|app| comparable(app) == comparable(program))
        })
    }
}

/// The MaTools programs installed next to this service: the desktop app,
/// and the service's own command line (the setup program runs it).
pub fn installed_apps() -> io::Result<Vec<PathBuf>> {
    let service = std::env::current_exe()?;
    let folder = service
        .parent()
        .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
    Ok(vec![folder.join("matools.exe"), service])
}

/// Serves every app that connects until `stop` completes, then tells them the
/// service is stopping and closes.
pub async fn serve(
    service: Arc<Service>,
    mut listener: Listener,
    stop: impl Future<Output = ()>,
) -> io::Result<()> {
    tracing::info!("listening for the desktop app");
    let mut connections = JoinSet::new();
    tokio::pin!(stop);
    loop {
        tokio::select! {
            () = &mut stop => break,
            accepted = listener.inner.accept() => match accepted {
                Ok(stream) => {
                    if listener.apps.is_some() {
                        match platform::program(&stream) {
                            Ok(program) if listener.allows(&program) => {}
                            Ok(program) => {
                                tracing::warn!(program = %program.display(), "refused a program that isn't MaTools");
                                continue;
                            }
                            Err(error) => {
                                tracing::warn!(%error, "refused a program that couldn't be named");
                                continue;
                            }
                        }
                    }
                    let caller = platform::caller(&stream);
                    // Subscribe before spawning so no event is missed.
                    let events = service.subscribe();
                    connections.spawn(serve_connection(service.clone(), stream, caller, events));
                }
                Err(error) => tracing::warn!(%error, "failed to accept a connection"),
            },
        }
    }
    service.shutdown();
    let _ = tokio::time::timeout(STOP_GRACE, connections.join_all()).await;
    Ok(())
}

/// Serves an app in this same process over `stream`, until it hangs up.
/// It has the rights of the process: Windows checks each change itself.
pub fn attach<S>(service: &Arc<Service>, stream: S)
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    // Subscribe before spawning so no event is missed.
    let events = service.subscribe();
    let caller: FindCaller = Box::new(|| Caller::Service);
    tokio::spawn(serve_connection(service.clone(), stream, caller, events));
}

/// Who is asking on a connection, found once the app has sent something.
type FindCaller = Box<dyn FnOnce() -> Caller + Send>;

async fn serve_connection<S>(
    service: Arc<Service>,
    stream: S,
    find_caller: FindCaller,
    mut events: broadcast::Receiver<Event>,
) where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    // Trace: the widgets ask on a new connection every few seconds.
    tracing::trace!("app connected");
    let (reader, mut writer) = tokio::io::split(stream);
    let mut lines = BufReader::new(reader).lines();
    let mut find_caller = Some(find_caller);
    let mut caller = Caller::Unknown;
    let mut seen: Option<(tokio::time::Instant, bool)> = None;
    loop {
        let message = tokio::select! {
            line = lines.next_line() => match line {
                Ok(Some(line)) => {
                    if let Some(find) = find_caller.take() {
                        caller = find();
                        seen = None;
                    }
                    ServiceMessage::Reply(answer(&service, &caller, &line).await)
                }
                Ok(None) => break,
                Err(error) => {
                    tracing::debug!(%error, "connection read failed");
                    break;
                }
            },
            event = events.recv() => match event {
                Ok(event) if crate::sensitive(&event) => {
                    // Looking an account up takes a moment, and messages can
                    // come fast.
                    let may_see = match seen {
                        Some((at, may_see)) if at.elapsed() < LOOK_UP_AGAIN => may_see,
                        _ => {
                            let may_see = caller.permission(&service) != Permission::NotApproved;
                            seen = Some((tokio::time::Instant::now(), may_see));
                            may_see
                        }
                    };
                    let event = if may_see { Some(event) } else { crate::for_reading_only(event) };
                    match event {
                        Some(event) => ServiceMessage::Event(event),
                        None => continue,
                    }
                }
                Ok(event) => ServiceMessage::Event(event),
                Err(broadcast::error::RecvError::Lagged(missed)) => {
                    tracing::warn!(missed, "a slow app missed events");
                    continue;
                }
                Err(broadcast::error::RecvError::Closed) => break,
            },
        };
        let last = message == ServiceMessage::Event(Event::ServiceStopping);
        if let Err(error) = write(&mut writer, &message).await {
            tracing::debug!(%error, "connection write failed");
            break;
        }
        if last {
            break;
        }
    }
    tracing::trace!("app disconnected");
}

async fn answer(service: &Service, caller: &Caller, line: &str) -> ReplyEnvelope {
    match decode_line::<RequestEnvelope>(line) {
        Ok(envelope) => ReplyEnvelope {
            id: envelope.id,
            result: service.handle_from(caller, envelope.request).await,
        },
        Err(error) => {
            tracing::warn!(%error, "unreadable request");
            ReplyEnvelope {
                id: request_id(line).unwrap_or(0),
                result: Err(ErrorReply {
                    code: "bad_request".into(),
                    detail: error.to_string(),
                }),
            }
        }
    }
}

/// Finds the id of a request that could not otherwise be read, so the app
/// still gets its error reply.
fn request_id(line: &str) -> Option<u64> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    value.get("id")?.as_u64()
}

async fn write<W: AsyncWrite + Unpin>(writer: &mut W, message: &ServiceMessage) -> io::Result<()> {
    writer.write_all(encode_line(message).as_bytes()).await?;
    writer.flush().await
}

#[cfg(unix)]
mod platform {
    use std::io;
    use std::path::PathBuf;

    use tokio::net::{UnixListener, UnixStream};

    use super::FindCaller;
    use crate::Caller;

    /// Outside Windows (development against the fake host): the service.
    pub fn caller(_stream: &UnixStream) -> FindCaller {
        Box::new(|| Caller::Service)
    }

    pub fn program(_stream: &UnixStream) -> io::Result<PathBuf> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }

    pub struct Listener {
        listener: UnixListener,
        path: PathBuf,
    }

    impl Listener {
        pub fn bind(endpoint: &str) -> io::Result<Self> {
            let path = PathBuf::from(endpoint);
            // A socket file left behind by a crashed run would block the bind.
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
            Ok(Listener {
                listener: UnixListener::bind(&path)?,
                path,
            })
        }

        pub async fn accept(&mut self) -> io::Result<UnixStream> {
            Ok(self.listener.accept().await?.0)
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;
    use std::io;

    use std::os::windows::io::{AsRawHandle, RawHandle};
    use std::path::PathBuf;

    use tokio::net::windows::named_pipe::{NamedPipeServer, PipeMode, ServerOptions};
    use windows_sys::Win32::Foundation::{FALSE, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;

    /// Who may open the pipe: SYSTEM, Administrators and its owner (a
    /// development build runs as the user) fully, any signed-in user
    /// (Authenticated Users) to read and write. Not `GW`, generic write: for
    /// a pipe that includes creating instances of it (0x4), with which
    /// another program could pose as the service.
    const PIPE_SDDL: &str = "D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;OW)(A;;0x12019b;;;AU)";

    use super::FindCaller;
    use crate::Caller;

    /// The connected app's user, once it has written to the pipe (Windows
    /// only lets the service act as the client after that).
    pub fn caller(stream: &NamedPipeServer) -> FindCaller {
        // As a number, to move into the closure; the pipe outlives it (both
        // live in the connection's task).
        let pipe = stream.as_raw_handle() as usize;
        Box::new(
            move || match matools_host::windows::users::pipe_client(pipe as RawHandle) {
                Ok(user) => Caller::User(user),
                Err(error) => {
                    tracing::warn!(%error, "couldn't tell which user the app runs as");
                    Caller::Unknown
                }
            },
        )
    }

    /// The program at the other end.
    pub fn program(stream: &NamedPipeServer) -> io::Result<PathBuf> {
        matools_host::windows::users::pipe_client_program(stream.as_raw_handle())
    }

    pub struct Listener {
        name: String,
        next: NamedPipeServer,
    }

    impl Listener {
        pub fn bind(endpoint: &str) -> io::Result<Self> {
            Ok(Listener {
                name: endpoint.to_string(),
                next: create(endpoint, true)?,
            })
        }

        pub async fn accept(&mut self) -> io::Result<NamedPipeServer> {
            self.next.connect().await?;
            // The next instance must exist before handing this one off, or a
            // connecting app gets "pipe busy".
            let fresh = create(&self.name, false)?;
            Ok(std::mem::replace(&mut self.next, fresh))
        }
    }

    fn create(name: &str, first: bool) -> io::Result<NamedPipeServer> {
        let mut options = ServerOptions::new();
        options
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .pipe_mode(PipeMode::Byte);

        let sddl: Vec<u16> = PIPE_SDDL.encode_utf16().chain(Some(0)).collect();
        let mut descriptor: *mut c_void = std::ptr::null_mut();
        // SAFETY: `sddl` is a NUL-terminated UTF-16 string; on success
        // `descriptor` receives a LocalAlloc'd buffer we free below.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: FALSE,
        };
        // SAFETY: `attributes` and the descriptor it points to are valid for
        // the duration of the call.
        let server = unsafe {
            options.create_with_security_attributes_raw(name, (&raw mut attributes).cast())
        };
        // SAFETY: `descriptor` came from the conversion above and is not used again.
        unsafe { LocalFree(descriptor) };
        server
    }
}
