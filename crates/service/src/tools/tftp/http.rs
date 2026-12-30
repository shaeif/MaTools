//! HTTP: the File Server over TCP 80, for web browsers and curl. One task
//! per connection and one request per connection (`Connection: close`).
//!
//! `GET` and `HEAD` send a file or a folder's listing page; `PUT` stores a
//! file when uploads are allowed (the listing page has a button for it).
//! With a user name set, every request needs it by Basic sign-in. No TLS,
//! like FTP.

use std::io::{self, Write};
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use matools_host::Files;
use matools_host::sockets::{TcpListener, TcpStream};
use matools_netlogic::ftp::Entry;
use matools_netlogic::http::{self, LONGEST_HEAD, REALM, RequestHead};
use matools_protocol::tftp::{TftpSettings, TransferDirection};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::task::JoinSet;

use super::places::Places;
use super::{PROGRESS_EVERY, Serving, read_full, signs_in};

/// How long a client has to send its request head.
const HEAD_WAIT: Duration = Duration::from_secs(30);
/// A connection on which nothing moves for this long during a transfer is
/// cut.
const IDLE: Duration = Duration::from_secs(60);
/// How much is read from a file or connection at a time.
const CHUNK: usize = 64 * 1024;
/// A failed sign-in waits this long before answering.
const WRONG_PASSWORD_DELAY: Duration = Duration::from_secs(1);

/// Takes connections on port 80.
pub(super) async fn serve(listener: Box<dyn TcpListener>, serving: Serving) -> io::Result<()> {
    // Dropped (ending every connection) when the server stops.
    let mut connections = JoinSet::new();
    let places = Places::default();
    loop {
        let (stream, from) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(error) => {
                tracing::debug!(%error, "HTTP accept failed");
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }
        };
        while connections.try_join_next().is_some() {}
        let SocketAddr::V4(from) = from else {
            continue;
        };
        let Some(place) = places.take(*from.ip()) else {
            tracing::debug!(%from, "too many HTTP connections at once");
            continue;
        };
        let connection = Connection {
            stream,
            client: *from.ip(),
            serving: serving.clone(),
        };
        connections.spawn(async move {
            let _place = place;
            if let Err(error) = connection.run().await {
                tracing::debug!(%error, %from, "HTTP connection ended by an error");
            }
        });
    }
}

struct Connection {
    stream: Box<dyn TcpStream>,
    client: Ipv4Addr,
    serving: Serving,
}

/// A short answer with a plain-text body.
struct Plain {
    status: u16,
    message: &'static str,
    headers: Vec<(&'static str, String)>,
}

impl Plain {
    fn new(status: u16, message: &'static str) -> Plain {
        Plain {
            status,
            message,
            headers: Vec::new(),
        }
    }

    fn with(mut self, name: &'static str, value: String) -> Plain {
        self.headers.push((name, value));
        self
    }
}

impl Connection {
    async fn run(mut self) -> io::Result<()> {
        let (head, early) = match tokio::time::timeout(HEAD_WAIT, self.read_head()).await {
            Ok(Ok(Some(read))) => read,
            Ok(Ok(None)) => return Ok(()),
            Ok(Err(answer)) => return self.answer(answer, false).await,
            Err(_) => {
                return self
                    .answer(Plain::new(408, "No request came."), false)
                    .await;
            }
        };
        tracing::debug!(client = %self.client, method = %head.method, target = %head.target, "HTTP request");
        let head_only = head.method == "HEAD";
        let outcome = self.handle(&head, early).await;
        match outcome {
            Ok(()) => Ok(()),
            Err(Handled::Answer(answer)) => self.answer(answer, head_only).await,
            Err(Handled::Io(error)) => Err(error),
        }
    }

    /// The request head, and whatever of the body came with it. `None`
    /// if the client closed before sending one.
    async fn read_head(&mut self) -> Result<Option<(RequestHead, Vec<u8>)>, Plain> {
        let mut received = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            if let Some(end) = http::head_end(&received) {
                let head = RequestHead::parse(&received[..end - 4])
                    .ok_or_else(|| Plain::new(400, "That isn't an HTTP/1 request."))?;
                return Ok(Some((head, received[end..].to_vec())));
            }
            if received.len() > LONGEST_HEAD {
                return Err(Plain::new(431, "The request head is too long."));
            }
            let read = self
                .stream
                .read(&mut chunk)
                .await
                .map_err(|_| Plain::new(400, "The connection broke."))?;
            if read == 0 {
                return Ok(None);
            }
            received.extend_from_slice(&chunk[..read]);
        }
    }

    async fn answer(&mut self, answer: Plain, head_only: bool) -> io::Result<()> {
        let body = format!("{}\n", answer.message);
        let mut headers = answer.headers;
        headers.push(("Content-Type", "text/plain; charset=utf-8".into()));
        headers.push(("Content-Length", body.len().to_string()));
        self.stream
            .write_all(http::response_head(answer.status, &headers).as_bytes())
            .await?;
        if !head_only {
            self.stream.write_all(body.as_bytes()).await?;
        }
        self.stream.shutdown().await
    }

    async fn handle(&mut self, head: &RequestHead, early: Vec<u8>) -> Result<(), Handled> {
        let settings = self
            .serving
            .settings()
            .ok_or(Plain::new(500, "The File Server has no settings."))?;
        let computer = self.serving.host.computer_name().unwrap_or_default();
        if !http::names_this_pc(head.header("host"), &computer) {
            return Err(Plain::new(
                421,
                "Use this PC's IP address, or its own name, in the address.",
            )
            .into());
        }
        check_sign_in(self.client, &settings, head).await?;
        let (parts, folder_address) =
            http::path(&head.target).ok_or(Plain::new(400, "That name isn't allowed."))?;
        match head.method.as_str() {
            "GET" | "HEAD" => self.send(&settings, head, &parts, folder_address).await,
            "PUT" => self.receive(&settings, head, &parts, early).await,
            _ => Err(Plain::new(405, "Only GET, HEAD and PUT are answered.")
                .with("Allow", "GET, HEAD, PUT".into())
                .into()),
        }
    }

    /// The file or folder at `parts`, if there is one.
    fn entry(&self, parts: &[String]) -> Option<Entry> {
        let (name, folder) = parts.split_last()?;
        self.serving
            .files
            .list_folder(&self.serving.root, folder)
            .ok()?
            .into_iter()
            .find(|e| e.name.eq_ignore_ascii_case(name))
            .map(|found| Entry {
                name: found.name,
                folder: found.folder,
                size: found.size,
                modified: found.modified,
            })
    }

    async fn send(
        &mut self,
        settings: &TftpSettings,
        head: &RequestHead,
        parts: &[String],
        folder_address: bool,
    ) -> Result<(), Handled> {
        let is_folder = parts.is_empty() || self.entry(parts).is_some_and(|e| e.folder);
        if is_folder {
            if !folder_address {
                let mut location = String::from("/");
                for part in parts {
                    location.push_str(&http::percent_encode(part));
                    location.push('/');
                }
                return Err(Plain::new(301, "This is a folder.")
                    .with("Location", location)
                    .into());
            }
            return self.send_listing(settings, head, parts).await;
        }
        let root = &self.serving.root;
        let (mut reader, size) = self.serving.files.open_file(root, parts).map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                Plain::new(404, "No such file.")
            } else {
                Plain::new(403, "The file can't be read.")
            }
        })?;
        let name = parts.last().map(String::as_str).unwrap_or_default();
        let mut headers = vec![
            ("Content-Type", http::content_type(name).into()),
            ("Content-Length", size.to_string()),
        ];
        if http::can_run_scripts(name) {
            // Shown, but as a page of its own: whoever uploaded it gets no
            // hold on the files or the sign-in of who opens it.
            headers.push(("Content-Security-Policy", "sandbox".into()));
        }
        let response = http::response_head(200, &headers);
        self.stream.write_all(response.as_bytes()).await?;
        if head.method == "HEAD" {
            return Ok(self.stream.shutdown().await?);
        }
        let mut record =
            self.serving
                .new_transfer(self.client, parts.join("/"), TransferDirection::Download);
        record.size = Some(size);
        self.serving.report(&record);
        let mut chunk = vec![0u8; CHUNK];
        let mut last_report = tokio::time::Instant::now();
        let outcome = loop {
            let length = match read_full(reader.as_mut(), &mut chunk) {
                Ok(length) => length,
                Err(_) => break Err("The file can't be read".to_string()),
            };
            if length == 0 {
                break self
                    .stream
                    .shutdown()
                    .await
                    .map_err(|_| "The client closed the connection".to_string());
            }
            match tokio::time::timeout(IDLE, self.stream.write_all(&chunk[..length])).await {
                Ok(Ok(())) => {}
                Ok(Err(_)) => break Err("The client closed the connection".to_string()),
                Err(_) => break Err("The client stopped receiving".to_string()),
            }
            record.transferred += length as u64;
            if last_report.elapsed() >= PROGRESS_EVERY {
                last_report = tokio::time::Instant::now();
                self.serving.report(&record);
            }
        };
        self.serving.finish(&mut record, outcome);
        Ok(())
    }

    async fn send_listing(
        &mut self,
        settings: &TftpSettings,
        head: &RequestHead,
        parts: &[String],
    ) -> Result<(), Handled> {
        let mut entries: Vec<Entry> = self
            .serving
            .files
            .list_folder(&self.serving.root, parts)
            .map_err(|_| Plain::new(404, "No such folder."))?
            .into_iter()
            .map(|found| Entry {
                name: found.name,
                folder: found.folder,
                size: found.size,
                modified: found.modified,
            })
            .collect();
        entries.sort_by(|a, b| {
            b.folder
                .cmp(&a.folder)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        let shown = if parts.is_empty() {
            "/".to_string()
        } else {
            format!("/{}/", parts.join("/"))
        };
        let page = http::listing(&shown, &entries, settings.allow_uploads);
        let response = http::response_head(
            200,
            &[
                ("Content-Type", "text/html; charset=utf-8".into()),
                ("Content-Length", page.len().to_string()),
                ("Cache-Control", "no-store".into()),
                ("X-Frame-Options", "DENY".into()),
            ],
        );
        self.stream.write_all(response.as_bytes()).await?;
        if head.method != "HEAD" {
            self.stream.write_all(page.as_bytes()).await?;
        }
        Ok(self.stream.shutdown().await?)
    }

    async fn receive(
        &mut self,
        settings: &TftpSettings,
        head: &RequestHead,
        parts: &[String],
        early: Vec<u8>,
    ) -> Result<(), Handled> {
        if !settings.allow_uploads {
            return Err(Plain::new(403, "Uploads are turned off.").into());
        }
        if parts.is_empty() {
            return Err(Plain::new(400, "Name the file to store.").into());
        }
        if head.header("transfer-encoding").is_some() {
            return Err(Plain::new(411, "Send the file with a Content-Length.").into());
        }
        let length: u64 = head
            .header("content-length")
            .and_then(|v| v.parse().ok())
            .ok_or(Plain::new(411, "Send the file with a Content-Length."))?;
        if early.len() as u64 > length {
            return Err(Plain::new(400, "More came than Content-Length says.").into());
        }
        let root = &self.serving.root;
        let mut writer = self
            .serving
            .files
            .create_file(root, parts, settings.allow_overwrite)
            .map_err(|error| match error.kind() {
                io::ErrorKind::AlreadyExists => Plain::new(409, "The file already exists."),
                _ => Plain::new(403, "The file can't be written."),
            })?;
        if head
            .header("expect")
            .is_some_and(|v| v.eq_ignore_ascii_case("100-continue"))
        {
            self.stream
                .write_all(b"HTTP/1.1 100 Continue\r\n\r\n")
                .await?;
        }
        let mut record =
            self.serving
                .new_transfer(self.client, parts.join("/"), TransferDirection::Upload);
        record.size = Some(length);
        self.serving.report(&record);

        // A failed upload drops `writer`, which throws the new file away.
        let outcome = match self
            .copy_body(writer.as_mut(), early, length, &mut record)
            .await
        {
            Ok(()) => writer.keep().map_err(|e| match e.kind() {
                io::ErrorKind::AlreadyExists => "The file already exists".to_string(),
                _ => "The file can't be written".to_string(),
            }),
            Err(reason) => Err(reason),
        };
        let stored = outcome.is_ok();
        self.serving.finish(&mut record, outcome);
        if stored {
            let location = format!(
                "/{}",
                parts
                    .iter()
                    .map(|p| http::percent_encode(p))
                    .collect::<Vec<_>>()
                    .join("/")
            );
            return Err(Plain::new(201, "Stored.").with("Location", location).into());
        }
        Err(Plain::new(500, "The upload failed; nothing was kept.").into())
    }

    /// Writes the request body (`early`, then the rest) into the new file.
    async fn copy_body(
        &mut self,
        writer: &mut (dyn Write + Send),
        early: Vec<u8>,
        length: u64,
        record: &mut matools_protocol::tftp::Transfer,
    ) -> Result<(), String> {
        writer
            .write_all(&early)
            .map_err(|_| "The file can't be written".to_string())?;
        record.transferred = early.len() as u64;
        let mut chunk = vec![0u8; CHUNK];
        let mut last_report = tokio::time::Instant::now();
        while record.transferred < length {
            let wanted = chunk.len().min((length - record.transferred) as usize);
            let read = tokio::time::timeout(IDLE, self.stream.read(&mut chunk[..wanted]))
                .await
                .map_err(|_| "The client stopped sending".to_string())?
                .map_err(|_| "The connection broke".to_string())?;
            if read == 0 {
                return Err("The client stopped before the whole file came".into());
            }
            writer
                .write_all(&chunk[..read])
                .map_err(|_| "The file can't be written".to_string())?;
            record.transferred += read as u64;
            if last_report.elapsed() >= PROGRESS_EVERY {
                last_report = tokio::time::Instant::now();
                self.serving.report(record);
            }
        }
        writer
            .flush()
            .map_err(|_| "The file can't be written".to_string())
    }
}

/// With a user name set: the request's Basic sign-in must match it.
async fn check_sign_in(
    client: Ipv4Addr,
    settings: &TftpSettings,
    head: &RequestHead,
) -> Result<(), Handled> {
    if settings.user_name.is_empty() {
        return Ok(());
    }
    let ask = || {
        Plain::new(
            401,
            "Sign in with the File Server's user name and password.",
        )
        .with(
            "WWW-Authenticate",
            format!("Basic realm=\"{REALM}\", charset=\"UTF-8\""),
        )
    };
    let Some((user, password)) = head
        .header("authorization")
        .and_then(http::basic_credentials)
    else {
        return Err(ask().into());
    };
    if signs_in(settings, &user, &password) {
        return Ok(());
    }
    tracing::info!(client = %client, %user, "HTTP sign-in refused");
    tokio::time::sleep(WRONG_PASSWORD_DELAY).await;
    Err(ask().into())
}

/// A request that wasn't answered by streaming a file or page: answer it
/// with a short message, or the connection broke.
enum Handled {
    Answer(Plain),
    Io(io::Error),
}

impl From<Plain> for Handled {
    fn from(answer: Plain) -> Handled {
        Handled::Answer(answer)
    }
}

impl From<io::Error> for Handled {
    fn from(error: io::Error) -> Handled {
        Handled::Io(error)
    }
}
