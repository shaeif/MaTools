//! A connection from the desktop app to the MaTools Service.
//!
//! ```no_run
//! # async fn demo() -> Result<(), matools_client::ClientError> {
//! use matools_client::Client;
//! use matools_protocol::{DEFAULT_ENDPOINT, Request};
//! let mut client = Client::connect(DEFAULT_ENDPOINT).await?;
//! let reply = client.request(Request::ServiceStatus).await?;
//! # Ok(()) }
//! ```

use std::collections::VecDeque;
use std::io;

use matools_protocol::{
    ErrorReply, Event, Reply, Request, RequestEnvelope, ServiceMessage, decode_line, encode_line,
};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader, Lines};

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    /// Nothing is listening on the endpoint: the MaTools Service is not running.
    #[error("the MaTools Service is not running")]
    NotRunning,
    /// The service closed the connection.
    #[error("the MaTools Service closed the connection")]
    Disconnected,
    /// The service could not carry out the request.
    #[error("the MaTools Service refused the request: {0:?}")]
    Refused(ErrorReply),
    /// The service answered with a reply for another kind of request.
    #[error("unexpected reply from the MaTools Service: {0:?}")]
    UnexpectedReply(Box<Reply>),
    #[error("unreadable message from the MaTools Service: {0}")]
    BadMessage(#[from] serde_json::Error),
    #[error(transparent)]
    Io(io::Error),
}

impl From<io::Error> for ClientError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound
            | io::ErrorKind::ConnectionRefused
            | io::ErrorKind::BrokenPipe
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::UnexpectedEof => ClientError::NotRunning,
            _ => ClientError::Io(error),
        }
    }
}

type Reader = Box<dyn AsyncRead + Send + Unpin>;
type Writer = Box<dyn AsyncWrite + Send + Unpin>;

/// One open connection. Requests are answered in turn; events that arrive
/// while waiting for a reply are kept for [`Client::next_event`].
pub struct Client {
    lines: Lines<BufReader<Reader>>,
    writer: Writer,
    next_id: u64,
    pending_events: VecDeque<Event>,
}

impl Client {
    /// Connects to the service listening on `endpoint`
    /// (normally [`matools_protocol::DEFAULT_ENDPOINT`]).
    pub async fn connect(endpoint: &str) -> Result<Self, ClientError> {
        let (reader, writer) = open(endpoint).await?;
        Ok(Client {
            lines: BufReader::new(reader).lines(),
            writer,
            next_id: 1,
            pending_events: VecDeque::new(),
        })
    }

    /// Talks to an engine at the other end of `stream`, in this process.
    pub fn over(stream: impl AsyncRead + AsyncWrite + Send + 'static) -> Self {
        let (reader, writer) = tokio::io::split(stream);
        Client {
            lines: BufReader::new(Box::new(reader) as Reader).lines(),
            writer: Box::new(writer),
            next_id: 1,
            pending_events: VecDeque::new(),
        }
    }

    /// Sends a request and waits for its reply.
    pub async fn request(&mut self, request: Request) -> Result<Reply, ClientError> {
        let id = self.next_id;
        self.next_id += 1;
        let line = encode_line(&RequestEnvelope { id, request });
        self.writer.write_all(line.as_bytes()).await?;
        self.writer.flush().await?;
        loop {
            match self.read_message().await? {
                ServiceMessage::Reply(reply) if reply.id == id => {
                    return reply.result.map_err(ClientError::Refused);
                }
                ServiceMessage::Reply(_) => continue,
                ServiceMessage::Event(event) => self.pending_events.push_back(event),
            }
        }
    }

    /// Waits for the next event from the service.
    pub async fn next_event(&mut self) -> Result<Event, ClientError> {
        if let Some(event) = self.pending_events.pop_front() {
            return Ok(event);
        }
        loop {
            if let ServiceMessage::Event(event) = self.read_message().await? {
                return Ok(event);
            }
        }
    }

    async fn read_message(&mut self) -> Result<ServiceMessage, ClientError> {
        match self.lines.next_line().await? {
            Some(line) => Ok(decode_line(&line)?),
            None => Err(ClientError::Disconnected),
        }
    }
}

#[cfg(unix)]
async fn open(endpoint: &str) -> io::Result<(Reader, Writer)> {
    let stream = tokio::net::UnixStream::connect(endpoint).await?;
    let (reader, writer) = stream.into_split();
    Ok((Box::new(reader), Box::new(writer)))
}

#[cfg(windows)]
async fn open(endpoint: &str) -> io::Result<(Reader, Writer)> {
    use std::time::Duration;
    use tokio::net::windows::named_pipe::ClientOptions;

    /// Windows' ERROR_PIPE_BUSY: every pipe instance is taken; retry shortly.
    const ERROR_PIPE_BUSY: i32 = 231;
    /// Windows' SECURITY_IMPERSONATION: the service may act as this app's
    /// user, and so reaches files with the user's rights rather than its own.
    const SECURITY_IMPERSONATION: u32 = 0x0002_0000;

    let mut attempts = 0;
    let pipe = loop {
        match ClientOptions::new()
            .security_qos_flags(SECURITY_IMPERSONATION)
            .open(endpoint)
        {
            Ok(pipe) => break pipe,
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && attempts < 20 => {
                attempts += 1;
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Err(e) => return Err(e),
        }
    };
    let (reader, writer) = tokio::io::split(pipe);
    Ok((Box::new(reader), Box::new(writer)))
}
