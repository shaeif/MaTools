//! FTP: the File Server over TCP 21. One task per client; files and
//! listings go over a second connection the client opens to one of
//! [`PASSIVE_PORTS`] (passive mode) or, if it asks, that the server opens
//! back to the client (active mode, never to another address).
//!
//! No TLS: `AUTH` is refused, so clients fall back to plain FTP.

use matools_host::Files;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use matools_host::files::FolderEntry;
use matools_host::sockets::{TcpListener, TcpStream};
use matools_netlogic::ftp::{self, Command, Entry};
use matools_protocol::tftp::{PASSIVE_PORTS, TftpSettings, Transfer, TransferDirection};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, ReadHalf, WriteHalf};
use tokio::task::JoinSet;

use super::places::Places;
use super::{PROGRESS_EVERY, Serving, read_full, signs_in};

/// A client that sends nothing for this long is signed off.
const IDLE: Duration = Duration::from_secs(300);
/// How long the client has to open a data connection.
const DATA_WAIT: Duration = Duration::from_secs(30);
/// Longer command lines are refused (and end the session).
const LONGEST_LINE: usize = 4096;
/// How much is read from a file or connection at a time.
const CHUNK: usize = 64 * 1024;
/// A failed sign-in waits this long before answering.
const WRONG_PASSWORD_DELAY: Duration = Duration::from_secs(1);

/// Takes clients on the control port.
pub(super) async fn serve(
    listener: Box<dyn TcpListener>,
    address: Ipv4Addr,
    serving: Serving,
) -> io::Result<()> {
    // Dropped (ending every session) when the server stops.
    let mut sessions = JoinSet::new();
    let places = Places::default();
    loop {
        let (stream, from) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(error) => {
                // A client that gave up before it was taken; not the end.
                tracing::debug!(%error, "FTP accept failed");
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }
        };
        while sessions.try_join_next().is_some() {}
        let SocketAddr::V4(from) = from else {
            continue;
        };
        let Some(place) = places.take(*from.ip()) else {
            tracing::debug!(%from, "too many FTP connections at once");
            continue;
        };
        tracing::info!(%from, "FTP client connected");
        let session = Session::new(stream, *from.ip(), address, serving.clone());
        sessions.spawn(async move {
            let _place = place;
            if let Err(error) = session.run().await {
                tracing::debug!(%error, %from, "FTP session ended by an error");
            }
            tracing::info!(%from, "FTP client gone");
        });
    }
}

/// How the next file or listing travels.
enum DataPlan {
    /// The client connects to this listener.
    Passive(Box<dyn TcpListener>),
    /// The server connects to the client here.
    Active(SocketAddrV4),
}

/// What to do after a command.
enum Flow {
    Continue,
    Quit,
}

struct Session {
    reader: BufReader<ReadHalf<Box<dyn TcpStream>>>,
    writer: WriteHalf<Box<dyn TcpStream>>,
    client: Ipv4Addr,
    address: Ipv4Addr,
    serving: Serving,
    /// The name sent with `USER`.
    user: Option<String>,
    signed_in: bool,
    /// The current folder, under the root.
    folder: Vec<String>,
    data: Option<DataPlan>,
    /// Where the next download starts (`REST`).
    restart: u64,
    /// The file `RNFR` named.
    rename_from: Option<Vec<String>>,
}

impl Session {
    fn new(
        stream: Box<dyn TcpStream>,
        client: Ipv4Addr,
        address: Ipv4Addr,
        serving: Serving,
    ) -> Session {
        let (reader, writer) = tokio::io::split(stream);
        Session {
            reader: BufReader::new(reader),
            writer,
            client,
            address,
            serving,
            user: None,
            signed_in: false,
            folder: Vec::new(),
            data: None,
            restart: 0,
            rename_from: None,
        }
    }

    async fn reply(&mut self, line: &str) -> io::Result<()> {
        self.writer.write_all(line.as_bytes()).await?;
        if !line.ends_with("\r\n") {
            self.writer.write_all(b"\r\n").await?;
        }
        self.writer.flush().await
    }

    async fn run(mut self) -> io::Result<()> {
        self.reply("220 MaTools File Server ready").await?;
        loop {
            let mut line = Vec::new();
            let read = tokio::time::timeout(
                IDLE,
                (&mut self.reader)
                    .take(LONGEST_LINE as u64 + 1)
                    .read_until(b'\n', &mut line),
            )
            .await;
            let Ok(read) = read else {
                return self
                    .reply("421 Signed off after 5 minutes without a command")
                    .await;
            };
            if read? == 0 {
                return Ok(());
            }
            if line.len() > LONGEST_LINE {
                return self.reply("500 Line too long").await;
            }
            let command = Command::parse(&String::from_utf8_lossy(&line));
            let logged = if command.verb == "PASS" {
                "****"
            } else {
                command.argument.as_str()
            };
            tracing::debug!(client = %self.client, verb = %command.verb, argument = %logged, "FTP command");
            if let Flow::Quit = self.handle(command).await? {
                return Ok(());
            }
        }
    }

    async fn handle(&mut self, command: Command) -> io::Result<Flow> {
        let argument = command.argument.as_str();
        // Anything that doesn't need a signed-in client.
        match command.verb.as_str() {
            "USER" => {
                self.user = Some(argument.to_string());
                self.signed_in = false;
                self.reply("331 Password required").await?;
                return Ok(Flow::Continue);
            }
            "PASS" => {
                let Some(user) = self.user.clone() else {
                    self.reply("503 Send USER first").await?;
                    return Ok(Flow::Continue);
                };
                let settings = self.settings();
                if settings
                    .as_ref()
                    .is_some_and(|s| signs_in(s, &user, argument))
                {
                    self.signed_in = true;
                    tracing::info!(client = %self.client, %user, "FTP sign-in");
                    self.reply("230 Signed in").await?;
                } else {
                    tracing::info!(client = %self.client, %user, "FTP sign-in refused");
                    tokio::time::sleep(WRONG_PASSWORD_DELAY).await;
                    self.reply("530 Wrong user name or password").await?;
                }
                return Ok(Flow::Continue);
            }
            "QUIT" => {
                self.reply("221 Goodbye").await?;
                return Ok(Flow::Quit);
            }
            "FEAT" => {
                self.reply(ftp::FEATURES).await?;
                return Ok(Flow::Continue);
            }
            "SYST" => {
                self.reply("215 UNIX Type: L8").await?;
                return Ok(Flow::Continue);
            }
            "NOOP" => {
                self.reply("200 OK").await?;
                return Ok(Flow::Continue);
            }
            "OPTS" => {
                let utf8 = argument.trim().eq_ignore_ascii_case("UTF8 ON");
                self.reply(if utf8 {
                    "200 UTF8 is on"
                } else {
                    "501 Option not understood"
                })
                .await?;
                return Ok(Flow::Continue);
            }
            "AUTH" | "PBSZ" | "PROT" | "CCC" => {
                self.reply("502 TLS isn't supported").await?;
                return Ok(Flow::Continue);
            }
            "HELP" => {
                self.reply("214 MaTools File Server").await?;
                return Ok(Flow::Continue);
            }
            _ if !self.signed_in => {
                self.reply("530 Sign in with USER and PASS first").await?;
                return Ok(Flow::Continue);
            }
            _ => {}
        }
        let Some(settings) = self.settings() else {
            self.reply("421 The File Server has no settings").await?;
            return Ok(Flow::Quit);
        };
        let rename_from = self.rename_from.take();
        match command.verb.as_str() {
            "PWD" | "XPWD" => {
                let path = ftp::quoted(&ftp::display(&self.folder));
                self.reply(&format!("257 {path} is the current folder"))
                    .await?;
            }
            "CWD" | "XCWD" => self.change_folder(argument).await?,
            "CDUP" | "XCUP" => self.change_folder("..").await?,
            "TYPE" => {
                let kind = argument.trim().to_ascii_uppercase();
                if ["A", "A N", "I", "L 8"].contains(&kind.as_str()) {
                    self.reply(&format!("200 Type set to {kind}")).await?;
                } else {
                    self.reply("504 Type not supported").await?;
                }
            }
            "MODE" => {
                let stream = argument.trim().eq_ignore_ascii_case("S");
                self.reply(if stream {
                    "200 Mode S"
                } else {
                    "504 Only stream mode"
                })
                .await?;
            }
            "STRU" => {
                let file = argument.trim().eq_ignore_ascii_case("F");
                self.reply(if file {
                    "200 Structure F"
                } else {
                    "504 Only file structure"
                })
                .await?;
            }
            "ALLO" => self.reply("202 No space needs reserving").await?,
            "STAT" => self.reply("211 MaTools File Server").await?,
            "ABOR" => self.reply("226 Nothing to abort").await?,
            "PASV" => self.passive(false).await?,
            "EPSV" => {
                if argument.trim().eq_ignore_ascii_case("ALL") {
                    self.reply("200 EPSV ALL accepted").await?;
                } else {
                    self.passive(true).await?;
                }
            }
            "PORT" => self.active(ftp::parse_port(argument)).await?,
            "EPRT" => self.active(ftp::parse_extended_port(argument)).await?,
            "REST" => match argument.trim().parse() {
                Ok(offset) => {
                    self.restart = offset;
                    self.reply(&format!("350 Restarting at {offset}")).await?;
                }
                Err(_) => self.reply("501 Not a number").await?,
            },
            "LIST" | "NLST" | "MLSD" => self.list(&command.verb, argument).await?,
            "MLST" => self.list_one(argument).await?,
            "SIZE" => match self.entry(argument) {
                Some(entry) if !entry.folder => {
                    self.reply(&format!("213 {}", entry.size)).await?;
                }
                _ => self.reply("550 No such file").await?,
            },
            "MDTM" => match self.entry(argument) {
                Some(entry) if !entry.folder => {
                    self.reply(&format!("213 {}", ftp::timestamp(entry.modified)))
                        .await?;
                }
                _ => self.reply("550 No such file").await?,
            },
            "RETR" => self.send_file(argument).await?,
            "STOR" => self.receive_file(&settings, argument).await?,
            "MKD" | "XMKD" => self.make_folder(&settings, argument).await?,
            "DELE" => self.delete(&settings, argument).await?,
            "RNFR" => self.rename_from(&settings, argument).await?,
            "RNTO" => self.rename_to(&settings, rename_from, argument).await?,
            "RMD" | "XRMD" => self.reply("550 Removing folders isn't supported").await?,
            _ => self.reply("502 Command not implemented").await?,
        }
        Ok(Flow::Continue)
    }

    fn settings(&self) -> Option<TftpSettings> {
        self.serving.settings()
    }

    fn resolve(&self, path: &str) -> Option<Vec<String>> {
        ftp::resolve(&self.folder, path.trim_end_matches(['\r', '\n']))
    }

    async fn change_folder(&mut self, path: &str) -> io::Result<()> {
        let folder = self.resolve(path);
        let exists = folder.as_ref().is_some_and(|parts| {
            self.serving
                .files
                .list_folder(&self.serving.root, parts)
                .is_ok()
        });
        match folder {
            Some(folder) if exists => {
                let shown = ftp::display(&folder);
                self.folder = folder;
                self.reply(&format!("250 Now in {shown}")).await
            }
            _ => self.reply("550 No such folder").await,
        }
    }

    /// The file or folder at `path`, if there is one.
    fn entry(&self, path: &str) -> Option<Entry> {
        let parts = self.resolve(path)?;
        let root = &self.serving.root;
        let Some((name, folder)) = parts.split_last() else {
            return Some(Entry {
                name: "/".into(),
                folder: true,
                size: 0,
                modified: self.serving.host.now(),
            });
        };
        self.serving
            .files
            .list_folder(root, folder)
            .ok()?
            .into_iter()
            .find(|e| e.name.eq_ignore_ascii_case(name))
            .map(entry)
    }

    async fn passive(&mut self, extended: bool) -> io::Result<()> {
        self.data = None;
        let (first, last) = PASSIVE_PORTS;
        let count = u32::from(last - first) + 1;
        // Start somewhere new each time, so a port a client just left in
        // TIME_WAIT isn't tried first.
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let start = NEXT.fetch_add(1, Ordering::Relaxed) % count;
        for step in 0..count {
            let port = first + ((start + step) % count) as u16;
            match self
                .serving
                .host
                .bind_tcp(SocketAddr::from((self.address, port)))
            {
                Ok(listener) => {
                    self.data = Some(DataPlan::Passive(listener));
                    let reply = if extended {
                        ftp::extended_passive_reply(port)
                    } else {
                        ftp::passive_reply(self.address, port)
                    };
                    return self.reply(&reply).await;
                }
                Err(error) if error.kind() == io::ErrorKind::AddrInUse => continue,
                Err(error) => {
                    tracing::warn!(%error, port, "could not open an FTP data port");
                    break;
                }
            }
        }
        self.reply("425 No data port is free").await
    }

    async fn active(&mut self, target: Option<SocketAddrV4>) -> io::Result<()> {
        self.data = None;
        match target {
            None => self.reply("501 Address not understood").await,
            // Never to another machine (the "bounce" attack) or a system port.
            Some(target) if *target.ip() != self.client || target.port() < 1024 => {
                self.reply("504 Only connections back to you, above port 1023")
                    .await
            }
            Some(target) => {
                self.data = Some(DataPlan::Active(target));
                self.reply("200 Will connect to you").await
            }
        }
    }

    /// The data connection for the transfer just announced.
    async fn open_data(&mut self) -> Option<Box<dyn TcpStream>> {
        match self.data.take()? {
            DataPlan::Passive(listener) => {
                let wait = async {
                    loop {
                        let (stream, from) = listener.accept().await.ok()?;
                        // Only the client signed in here may take the data.
                        if from.ip() == std::net::IpAddr::V4(self.client) {
                            return Some(stream);
                        }
                        tracing::info!(%from, client = %self.client, "FTP data connection from another address refused");
                    }
                };
                tokio::time::timeout(DATA_WAIT, wait).await.ok().flatten()
            }
            DataPlan::Active(target) => {
                let connect = self.serving.host.open_tcp(self.address, target.into());
                tokio::time::timeout(DATA_WAIT, connect).await.ok()?.ok()
            }
        }
    }

    async fn list(&mut self, verb: &str, argument: &str) -> io::Result<()> {
        // `LIST -la` and `LIST -a cfg`: the options mean nothing here.
        let path = argument
            .split(' ')
            .skip_while(|word| word.starts_with('-'))
            .collect::<Vec<_>>()
            .join(" ");
        let Some(parts) = self.resolve(&path) else {
            return self.reply("550 No such folder").await;
        };
        let root = &self.serving.root;
        let mut entries: Vec<Entry> = match self.serving.files.list_folder(root, &parts) {
            Ok(entries) => entries.into_iter().map(entry).collect(),
            // `LIST file` shows just that file.
            Err(_) if verb == "LIST" => match self.entry(&path) {
                Some(one) if !one.folder => vec![one],
                _ => return self.reply("550 No such folder").await,
            },
            Err(_) => return self.reply("550 No such folder").await,
        };
        entries.sort_by(|a, b| b.folder.cmp(&a.folder).then_with(|| a.name.cmp(&b.name)));
        let now = self.serving.host.now();
        let listing: String = entries
            .iter()
            .map(|e| match verb {
                "NLST" => format!("{}\r\n", e.name),
                "MLSD" => format!("{} {}\r\n", ftp::facts(e), e.name),
                _ => format!("{}\r\n", ftp::list_line(e, now)),
            })
            .collect();
        self.reply("150 Here comes the listing").await?;
        let Some(mut data) = self.open_data().await else {
            return self.reply("425 No data connection").await;
        };
        let sent = async {
            data.write_all(listing.as_bytes()).await?;
            data.shutdown().await
        }
        .await;
        match sent {
            Ok(()) => self.reply("226 Listing sent").await,
            Err(_) => self.reply("426 Listing cut short").await,
        }
    }

    async fn list_one(&mut self, argument: &str) -> io::Result<()> {
        let path = if argument.trim().is_empty() {
            "."
        } else {
            argument
        };
        match self.entry(path) {
            Some(found) => {
                let shown = ftp::display(&self.resolve(path).unwrap_or_default());
                self.reply(&format!(
                    "250-Listing\r\n {} {shown}\r\n250 End",
                    ftp::facts(&found)
                ))
                .await
            }
            None => self.reply("550 Not found").await,
        }
    }

    async fn send_file(&mut self, argument: &str) -> io::Result<()> {
        let restart = std::mem::take(&mut self.restart);
        let Some(parts) = self.resolve(argument).filter(|p| !p.is_empty()) else {
            return self.reply("550 That file name isn't allowed").await;
        };
        let root = &self.serving.root;
        let (mut reader, size) = match self.serving.files.open_file(root, &parts) {
            Ok(opened) => opened,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return self.reply("550 No such file").await;
            }
            Err(_) => return self.reply("550 The file can't be read").await,
        };
        if restart > 0 && io::copy(&mut reader.as_mut().take(restart), &mut io::sink())? < restart {
            return self.reply("554 That is past the end of the file").await;
        }
        let mut record =
            self.serving
                .new_transfer(self.client, parts.join("/"), TransferDirection::Download);
        record.size = Some(size);
        record.transferred = restart;
        self.serving.report(&record);
        self.reply(&format!("150 Sending {} ({size} bytes)", parts.join("/")))
            .await?;
        let Some(data) = self.open_data().await else {
            self.serving.finish(
                &mut record,
                Err("The client didn't open a data connection".into()),
            );
            return self.reply("425 No data connection").await;
        };
        let outcome = send(data, reader.as_mut(), &self.serving, &mut record).await;
        let ok = outcome.is_ok();
        self.serving.finish(&mut record, outcome);
        self.reply(if ok {
            "226 File sent"
        } else {
            "426 Transfer cut short"
        })
        .await
    }

    async fn receive_file(&mut self, settings: &TftpSettings, argument: &str) -> io::Result<()> {
        if std::mem::take(&mut self.restart) > 0 {
            return self.reply("554 Resuming uploads isn't supported").await;
        }
        if !settings.allow_uploads {
            return self.reply("550 Uploads are turned off").await;
        }
        let Some(parts) = self.resolve(argument).filter(|p| !p.is_empty()) else {
            return self.reply("553 That file name isn't allowed").await;
        };
        let root = &self.serving.root;
        let mut writer =
            match self
                .serving
                .files
                .create_file(root, &parts, settings.allow_overwrite)
            {
                Ok(writer) => writer,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    return self.reply("550 The file already exists").await;
                }
                Err(_) => return self.reply("550 The file can't be written").await,
            };
        let mut record =
            self.serving
                .new_transfer(self.client, parts.join("/"), TransferDirection::Upload);
        self.serving.report(&record);
        self.reply(&format!("150 Ready for {}", parts.join("/")))
            .await?;
        let Some(data) = self.open_data().await else {
            self.serving.finish(
                &mut record,
                Err("The client didn't open a data connection".into()),
            );
            return self.reply("425 No data connection").await;
        };
        // A failed upload drops `writer`, which throws the new file away.
        let outcome = match receive(data, writer.as_mut(), &self.serving, &mut record).await {
            Ok(()) => writer.keep().map_err(|e| match e.kind() {
                io::ErrorKind::AlreadyExists => "The file already exists".to_string(),
                _ => "The file can't be written".to_string(),
            }),
            Err(reason) => Err(reason),
        };
        let ok = outcome.is_ok();
        self.serving.finish(&mut record, outcome);
        self.reply(if ok {
            "226 File received"
        } else {
            "426 Upload failed; nothing was kept"
        })
        .await
    }

    async fn make_folder(&mut self, settings: &TftpSettings, argument: &str) -> io::Result<()> {
        if !settings.allow_uploads {
            return self.reply("550 Uploads are turned off").await;
        }
        let Some(parts) = self.resolve(argument).filter(|p| !p.is_empty()) else {
            return self.reply("553 That folder name isn't allowed").await;
        };
        match self.serving.files.make_folder(&self.serving.root, &parts) {
            Ok(()) => {
                let path = ftp::quoted(&ftp::display(&parts));
                self.reply(&format!("257 {path} created")).await
            }
            Err(_) => self.reply("550 The folder can't be made").await,
        }
    }

    async fn delete(&mut self, settings: &TftpSettings, argument: &str) -> io::Result<()> {
        if !(settings.allow_uploads && settings.allow_overwrite) {
            return self
                .reply("550 Deleting needs uploads and replacing files allowed")
                .await;
        }
        let Some(parts) = self.resolve(argument).filter(|p| !p.is_empty()) else {
            return self.reply("550 No such file").await;
        };
        match self.serving.files.delete_file(&self.serving.root, &parts) {
            Ok(()) => {
                tracing::info!(client = %self.client, file = %parts.join("/"), "FTP delete");
                self.reply("250 Deleted").await
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                self.reply("550 No such file").await
            }
            Err(_) => self.reply("550 The file can't be deleted").await,
        }
    }

    async fn rename_from(&mut self, settings: &TftpSettings, argument: &str) -> io::Result<()> {
        if !settings.allow_uploads {
            return self.reply("550 Uploads are turned off").await;
        }
        match self.resolve(argument).filter(|p| !p.is_empty()) {
            Some(parts) if self.entry(argument).is_some() => {
                self.rename_from = Some(parts);
                self.reply("350 Send RNTO with the new name").await
            }
            _ => self.reply("550 Not found").await,
        }
    }

    async fn rename_to(
        &mut self,
        settings: &TftpSettings,
        from: Option<Vec<String>>,
        argument: &str,
    ) -> io::Result<()> {
        let Some(from) = from else {
            return self.reply("503 Send RNFR first").await;
        };
        let Some(to) = self.resolve(argument).filter(|p| !p.is_empty()) else {
            return self.reply("553 That name isn't allowed").await;
        };
        match self
            .serving
            .files
            .rename(&self.serving.root, &from, &to, settings.allow_overwrite)
        {
            Ok(()) => self.reply("250 Renamed").await,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                self.reply("550 Something already has that name").await
            }
            Err(_) => self.reply("550 It can't be renamed").await,
        }
    }
}

fn entry(found: FolderEntry) -> Entry {
    Entry {
        name: found.name,
        folder: found.folder,
        size: found.size,
        modified: found.modified,
    }
}

/// Copies the file to the data connection, reporting progress.
async fn send(
    mut data: Box<dyn TcpStream>,
    reader: &mut (dyn Read + Send),
    serving: &Serving,
    record: &mut Transfer,
) -> Result<(), String> {
    let mut chunk = vec![0u8; CHUNK];
    let mut last_report = tokio::time::Instant::now();
    loop {
        let length =
            read_full(reader, &mut chunk).map_err(|_| "The file can't be read".to_string())?;
        if length == 0 {
            break;
        }
        tokio::time::timeout(IDLE, data.write_all(&chunk[..length]))
            .await
            .map_err(|_| "The client stopped receiving".to_string())?
            .map_err(|_| "The client closed the connection".to_string())?;
        record.transferred += length as u64;
        if last_report.elapsed() >= PROGRESS_EVERY {
            last_report = tokio::time::Instant::now();
            serving.report(record);
        }
    }
    data.shutdown()
        .await
        .map_err(|_| "The client closed the connection".to_string())
}

/// Copies the data connection into the new file until the client closes it.
async fn receive(
    mut data: Box<dyn TcpStream>,
    writer: &mut (dyn Write + Send),
    serving: &Serving,
    record: &mut Transfer,
) -> Result<(), String> {
    let mut chunk = vec![0u8; CHUNK];
    let mut last_report = tokio::time::Instant::now();
    loop {
        let length = tokio::time::timeout(IDLE, data.read(&mut chunk))
            .await
            .map_err(|_| "The client stopped sending".to_string())?
            .map_err(|_| "The connection broke".to_string())?;
        if length == 0 {
            return writer
                .flush()
                .map_err(|_| "The file can't be written".to_string());
        }
        writer
            .write_all(&chunk[..length])
            .map_err(|_| "The file can't be written".to_string())?;
        record.transferred += length as u64;
        if last_report.elapsed() >= PROGRESS_EVERY {
            last_report = tokio::time::Instant::now();
            serving.report(record);
        }
    }
}
