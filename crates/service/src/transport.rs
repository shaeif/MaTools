//! Puts a [`Service`] on the local endpoint (named pipe on Windows, Unix
//! socket elsewhere), one task per connected app.
//!
//! Each line an app writes is a [`RequestEnvelope`]; each line written back
//! is a [`ServiceMessage`]. Requests on one connection are answered in order.

use std::future::Future;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use matools_protocol::{
    ErrorReply, Event, ReplyEnvelope, RequestEnvelope, ServiceMessage, decode_line, encode_line,
};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::broadcast;
use tokio::task::JoinSet;

use crate::Service;

/// How long open connections get to pass on the stopping event.
const STOP_GRACE: Duration = Duration::from_secs(2);

/// The bound local endpoint, waiting for apps to connect.
pub struct Listener {
    inner: platform::Listener,
}

impl Listener {
    /// Claims `endpoint` (normally [`matools_protocol::DEFAULT_ENDPOINT`]).
    pub fn bind(endpoint: &str) -> io::Result<Self> {
        Ok(Listener {
            inner: platform::Listener::bind(endpoint)?,
        })
    }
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
                    // Subscribe before spawning so no event is missed.
                    let events = service.subscribe();
                    connections.spawn(serve_connection(service.clone(), stream, events));
                }
                Err(error) => tracing::warn!(%error, "failed to accept a connection"),
            },
        }
    }
    service.shutdown();
    let _ = tokio::time::timeout(STOP_GRACE, connections.join_all()).await;
    Ok(())
}

async fn serve_connection<S>(
    service: Arc<Service>,
    stream: S,
    mut events: broadcast::Receiver<Event>,
) where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    // Trace: the widgets ask on a new connection every few seconds.
    tracing::trace!("app connected");
    let (reader, mut writer) = tokio::io::split(stream);
    let mut lines = BufReader::new(reader).lines();
    loop {
        let message = tokio::select! {
            line = lines.next_line() => match line {
                Ok(Some(line)) => ServiceMessage::Reply(answer(&service, &line).await),
                Ok(None) => break,
                Err(error) => {
                    tracing::debug!(%error, "connection read failed");
                    break;
                }
            },
            event = events.recv() => match event {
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

async fn answer(service: &Service, line: &str) -> ReplyEnvelope {
    match decode_line::<RequestEnvelope>(line) {
        Ok(envelope) => ReplyEnvelope {
            id: envelope.id,
            result: service.handle(envelope.request).await,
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

    use tokio::net::windows::named_pipe::{NamedPipeServer, PipeMode, ServerOptions};
    use windows_sys::Win32::Foundation::{FALSE, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;

    /// Who may open the pipe: SYSTEM and Administrators fully, any signed-in
    /// user (Authenticated Users) to read and write. Generic read/write does
    /// not include creating pipe instances, so other programs cannot pose as
    /// the service.
    const PIPE_SDDL: &str = "D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;AU)";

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
