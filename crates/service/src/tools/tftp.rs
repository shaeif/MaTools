//! File Server: serves files from a root folder on one interface, by TFTP
//! (UDP 69, here), FTP ([`ftp`]), SFTP ([`sftp`]) or HTTP ([`http`]). Settings are saved in
//! the `tftp` document (it began as the TFTP Server).
//!
//! Every connection and transfer runs in a task owned by the server, so
//! stopping the server ends them all. Uploads are refused unless allowed,
//! and so is replacing a file; file names are checked to stay inside the
//! root folder.
//!
//! Files are reached as the user of the app that started the server
//! ([`crate::Caller`]), so clients get no further than that user could. The
//! root can't be in, or hold, Windows' own folders, and is resolved when the
//! server starts: a root later replaced by a link is refused.
//!
//! TFTP: each transfer runs on its own socket (a new port, as RFC 1350
//! asks).

mod ftp;
mod http;
mod places;
mod sftp;

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, UNIX_EPOCH};

use matools_host::files::FilesAs;
use matools_host::firewall::RuleProtocol;
use matools_host::sockets::UdpSocket;
use matools_host::{Files, Host};
use matools_netlogic::tftp::{self, Direction, Packet, error};
use matools_protocol::service::Server as ServerName;
use matools_protocol::tftp::{
    FileProtocol, PASSIVE_PORTS, TftpSettings, TftpState, Transfer, TransferDirection,
    TransferStatus,
};
use matools_protocol::{ErrorReply, Event};
use serde::{Deserialize, Serialize};
use tokio::task::JoinSet;

use crate::servers::{self, Events, Opening};
use crate::{Caller, Service};

const SETTINGS_DOCUMENT: &str = "tftp";
/// Transfers kept for the widget.
const KEPT_TRANSFERS: usize = 20;
/// Sends of one packet before a transfer gives up.
const ATTEMPTS: u32 = 5;
/// Room for an answer without file data, such as an error with its message.
const SMALL_PACKET: usize = 1024;
/// Windows' WSAEMSGSIZE: a datagram didn't fit the buffer.
const MESSAGE_TOO_LONG: i32 = 10040;
/// How often a running transfer reports progress.
const PROGRESS_EVERY: Duration = Duration::from_millis(250);

#[derive(Clone, Default)]
pub(crate) struct State {
    shared: Arc<Mutex<Shared>>,
}

#[derive(Default)]
struct Shared {
    /// The `tftp` document once read (`Some(None)`: never saved).
    settings: Option<Option<TftpSettings>>,
    /// The address served on, while running.
    address: Option<Ipv4Addr>,
    /// The SFTP key's fingerprint, once read or made.
    host_key: Option<String>,
    /// While running: the SID of the user whose rights files are reached
    /// with (None: the service's own).
    serving_as: Option<String>,
    /// Newest first.
    transfers: VecDeque<Transfer>,
    last_id: u64,
}

impl State {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().expect("tftp")
    }
}

impl Shared {
    fn settings(&mut self, host: &dyn Host) -> Option<TftpSettings> {
        self.settings
            .get_or_insert_with(|| {
                let document = host.load(SETTINGS_DOCUMENT).ok().flatten()?;
                serde_json::from_str::<SettingsDocument>(&document)
                    .ok()
                    .map(|d| d.settings)
            })
            .clone()
    }

    fn state(&mut self, host: &dyn Host, running: bool) -> TftpState {
        let settings = self.settings(host);
        let sftp = settings
            .as_ref()
            .is_some_and(|s| s.protocol == FileProtocol::Sftp);
        if sftp && self.host_key.is_none() {
            self.host_key = sftp::saved_fingerprint(host);
        }
        TftpState {
            running,
            address: if running { self.address } else { None },
            host_key: if sftp { self.host_key.clone() } else { None },
            settings,
            transfers: self.transfers.iter().cloned().collect(),
        }
    }

    /// A new transfer, not yet reported.
    fn new_transfer(
        &mut self,
        host: &dyn Host,
        client: Ipv4Addr,
        file: String,
        direction: TransferDirection,
    ) -> Transfer {
        self.last_id += 1;
        Transfer {
            id: self.last_id,
            client,
            file,
            direction,
            size: None,
            transferred: 0,
            status: TransferStatus::Active,
            error: None,
            started_at: host
                .now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64),
        }
    }

    /// Records or updates a transfer.
    fn record(&mut self, transfer: &Transfer) {
        match self.transfers.iter_mut().find(|t| t.id == transfer.id) {
            Some(existing) => *existing = transfer.clone(),
            None => {
                self.transfers.push_front(transfer.clone());
                self.transfers.truncate(KEPT_TRANSFERS);
            }
        }
    }
}

#[derive(Serialize, Deserialize)]
struct SettingsDocument {
    version: u32,
    settings: TftpSettings,
}

pub(crate) fn state(service: &Service) -> TftpState {
    let running = service.servers.is_running(ServerName::Tftp);
    service.tftp.lock().state(service.host(), running)
}

pub(crate) async fn save_settings(
    service: &Service,
    caller: &Caller,
    settings: TftpSettings,
) -> Result<TftpState, ErrorReply> {
    let root = settings.root.trim().to_string();
    if !Path::new(&root).is_absolute() && !looks_absolute(&root) {
        return Err(ErrorReply {
            code: "invalid_folder".into(),
            detail: format!("{root} is not a full path"),
        });
    }
    if service.host().system_folder(Path::new(&root)) {
        return Err(system_folder(&root));
    }
    let settings = TftpSettings { root, ..settings };
    let document = serde_json::to_string_pretty(&SettingsDocument {
        version: 1,
        settings: settings.clone(),
    })
    .expect("tftp settings serialise");
    service
        .host()
        .save(SETTINGS_DOCUMENT, &document)
        .map_err(|error| ErrorReply {
            code: "save_failed".into(),
            detail: error.to_string(),
        })?;
    let previous = {
        let mut shared = service.tftp.lock();
        let previous = shared.settings(service.host());
        shared.settings = Some(Some(settings.clone()));
        previous
    };
    tracing::info!(
        adapter_id = %settings.adapter_id,
        root = %settings.root,
        protocol = ?settings.protocol,
        allow_uploads = settings.allow_uploads,
        allow_overwrite = settings.allow_overwrite,
        user_name = %settings.user_name,
        "File Server settings saved"
    );
    // Transfers and sign-ins read the settings as they happen, so only
    // another interface, protocol or root needs a restart (the root is
    // checked and resolved at the start).
    if service.servers.is_running(ServerName::Tftp)
        && previous.is_none_or(|p| {
            p.adapter_id != settings.adapter_id
                || p.protocol != settings.protocol
                || p.root != settings.root
        })
    {
        stop(service).await;
        return start(service, caller).await;
    }
    let now = state(service);
    service.publish(Event::TftpChanged(now.clone()));
    Ok(now)
}

/// The error for a root in, or holding, Windows' own folders.
fn system_folder(root: &str) -> ErrorReply {
    ErrorReply {
        code: "system_folder".into(),
        detail: format!("{root} is in or holds Windows' own folders"),
    }
}

/// `C:\…` or `\\server\share\…`, also when checked on another platform.
fn looks_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    (bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\')
        || path.starts_with(r"\\")
}

pub(crate) async fn start(service: &Service, caller: &Caller) -> Result<TftpState, ErrorReply> {
    let settings = service
        .tftp
        .lock()
        .settings(service.host())
        .ok_or_else(|| ErrorReply {
            code: "no_settings".into(),
            detail: "save the settings first".into(),
        })?;
    let adapter = crate::tools::ip_config::adapters(service)
        .await?
        .adapters
        .into_iter()
        .find(|a| a.id == settings.adapter_id)
        .ok_or_else(|| ErrorReply {
            code: "adapter_not_found".into(),
            detail: format!("no adapter {}", settings.adapter_id),
        })?;
    let address = adapter
        .addresses
        .first()
        .map(|a| a.address)
        .ok_or_else(|| ErrorReply {
            code: "no_address".into(),
            detail: format!("{} has no IPv4 address", adapter.name),
        })?;
    let files = caller.files(service)?;
    if files.system_folder(Path::new(&settings.root)) {
        return Err(system_folder(&settings.root));
    }
    let root = files
        .resolve_folder(Path::new(&settings.root))
        .map_err(|error| match error.kind() {
            io::ErrorKind::PermissionDenied => ErrorReply {
                code: "root_denied".into(),
                detail: format!("{}: {error}", settings.root),
            },
            _ => ErrorReply {
                code: "root_not_found".into(),
                detail: format!("{} doesn't exist", settings.root),
            },
        })?;

    servers::stop(service, ServerName::Tftp).await;
    let serving_as = files.user().map(|user| user.sid().to_string());
    let serving = Serving {
        host: service.host_handle(),
        events: service.events_handle(),
        state: service.tftp.clone(),
        files,
        root,
    };
    let protocol = settings.protocol;
    let port = protocol.port();
    let in_use = |error: io::Error| {
        tracing::warn!(%error, %address, port, "could not open the File Server port");
        ErrorReply {
            code: if error.kind() == io::ErrorKind::AddrInUse {
                "port_in_use"
            } else {
                "start_failed"
            }
            .into(),
            detail: error.to_string(),
        }
    };
    let protocols = match protocol {
        FileProtocol::Tftp => vec![RuleProtocol::Udp(port)],
        FileProtocol::Ftp => vec![
            RuleProtocol::Tcp(port),
            RuleProtocol::TcpRange(PASSIVE_PORTS.0, PASSIVE_PORTS.1),
        ],
        FileProtocol::Sftp | FileProtocol::Http => vec![RuleProtocol::Tcp(port)],
    };
    let opening = Opening {
        protocols,
        interface: Some(adapter.name.clone()),
    };
    servers::before_opening(service, ServerName::Tftp, &opening).await?;
    let host = service.host();
    let serve: servers::Serve = match protocol {
        FileProtocol::Tftp => {
            let socket = host
                .bind_udp(SocketAddr::from((address, port)))
                .map_err(in_use)?;
            Box::pin(serve(socket, address, serving))
        }
        FileProtocol::Ftp => {
            let listener = host
                .bind_tcp(SocketAddr::from((address, port)))
                .map_err(in_use)?;
            Box::pin(ftp::serve(listener, address, serving))
        }
        FileProtocol::Sftp => {
            // Making the keys the first time takes a moment (RSA).
            let keys_host = service.host_handle();
            let keys = tokio::task::spawn_blocking(move || sftp::host_keys(keys_host.as_ref()))
                .await
                .unwrap_or_else(|error| Err(io::Error::other(error)))
                .map_err(|error| {
                    tracing::warn!(%error, "could not read or make the SFTP key");
                    ErrorReply {
                        code: "start_failed".into(),
                        detail: error.to_string(),
                    }
                })?;
            service.tftp.lock().host_key = Some(sftp::fingerprint(&keys));
            let listener = host
                .bind_tcp(SocketAddr::from((address, port)))
                .map_err(in_use)?;
            Box::pin(sftp::serve(listener, keys, serving))
        }
        FileProtocol::Http => {
            let listener = host
                .bind_tcp(SocketAddr::from((address, port)))
                .map_err(in_use)?;
            Box::pin(http::serve(listener, serving))
        }
    };
    {
        let mut shared = service.tftp.lock();
        shared.address = Some(address);
        shared.serving_as = serving_as.clone();
    }
    tracing::info!(?protocol, %address, port, as_user = ?serving_as, "File Server starting");
    if let Err(error) = servers::start(service, ServerName::Tftp, opening, serve).await {
        service.tftp.lock().address = None;
        return Err(error);
    }
    let now = state(service);
    service.publish(Event::TftpChanged(now.clone()));
    Ok(now)
}

pub(crate) async fn stop(service: &Service) -> TftpState {
    servers::stop(service, ServerName::Tftp).await;
    {
        let mut shared = service.tftp.lock();
        shared.address = None;
        shared.serving_as = None;
        // Transfers ended with the server.
        for transfer in shared.transfers.iter_mut() {
            if transfer.status == TransferStatus::Active {
                transfer.status = TransferStatus::Failed;
                transfer.error = Some("The server was stopped".into());
            }
        }
    }
    let now = state(service);
    service.publish(Event::TftpChanged(now.clone()));
    now
}

/// While running: the SID of the user whose rights the File Server has
/// (None: the service's own), to start it again as them after an update.
pub(crate) fn serving_as(service: &Service) -> Option<String> {
    service.tftp.lock().serving_as.clone()
}

/// What a running server's connections and transfers share.
#[derive(Clone)]
struct Serving {
    host: Arc<dyn Host>,
    events: Events,
    state: State,
    /// Files as the user who started the server.
    files: Arc<FilesAs>,
    /// The root folder, resolved when the server started.
    root: PathBuf,
}

impl Serving {
    /// The settings as they are now (they can change while serving).
    fn settings(&self) -> Option<TftpSettings> {
        self.state.lock().settings(self.host.as_ref())
    }

    fn new_transfer(
        &self,
        client: Ipv4Addr,
        file: String,
        direction: TransferDirection,
    ) -> Transfer {
        self.state
            .lock()
            .new_transfer(self.host.as_ref(), client, file, direction)
    }

    fn report(&self, transfer: &Transfer) {
        self.state.lock().record(transfer);
        let _ = self.events.send(Event::TftpTransfer(transfer.clone()));
    }

    /// Ends a transfer: done, or failed for `reason`.
    fn finish(&self, transfer: &mut Transfer, outcome: Result<(), String>) {
        match outcome {
            Ok(()) => {
                transfer.status = TransferStatus::Done;
                tracing::info!(client = %transfer.client, file = %transfer.file, bytes = transfer.transferred, "File Server transfer done");
            }
            Err(reason) => {
                tracing::info!(client = %transfer.client, file = %transfer.file, %reason, "File Server transfer failed");
                transfer.status = TransferStatus::Failed;
                transfer.error = Some(reason);
            }
        }
        self.report(transfer);
    }
}

/// Whether `user_name` and `password` may sign in to FTP, SFTP or HTTP.
fn signs_in(settings: &TftpSettings, user_name: &str, password: &str) -> bool {
    settings.user_name.is_empty()
        || (user_name == settings.user_name && password == settings.password)
}

/// TFTP: takes requests on port 69 and starts a transfer for each.
async fn serve(socket: Box<dyn UdpSocket>, address: Ipv4Addr, serving: Serving) -> io::Result<()> {
    // Dropped (aborting every transfer) when the server stops.
    let mut transfers = JoinSet::new();
    let places = places::Places::default();
    let mut buffer = vec![0u8; 65_536];
    loop {
        let (length, from) = socket.recv_from(&mut buffer).await?;
        while transfers.try_join_next().is_some() {}
        let SocketAddr::V4(client) = from else {
            continue;
        };
        match Packet::parse(&buffer[..length]) {
            Some(Packet::Request {
                direction,
                file,
                options,
                ..
            }) => {
                let Some(settings) = serving.settings() else {
                    continue;
                };
                // No answer: the client asks again, and one that is flooding
                // gets nothing back.
                let Some(place) = places.take(*client.ip()) else {
                    tracing::debug!(%from, "too many TFTP transfers at once");
                    continue;
                };
                tracing::info!(%from, %file, ?direction, "TFTP request");
                let transfer = transfer(
                    Context {
                        serving: serving.clone(),
                        settings,
                    },
                    address,
                    *client.ip(),
                    from,
                    direction,
                    file,
                    options,
                );
                transfers.spawn(async move {
                    transfer.await;
                    drop(place);
                });
            }
            // Anything else on port 69 belongs to no transfer.
            Some(_) => {
                let _ = socket
                    .send_to(
                        &error_packet(error::UNKNOWN_TRANSFER, "Unknown transfer ID"),
                        from,
                    )
                    .await;
            }
            None => {}
        }
    }
}

/// One TFTP transfer's view: the settings as it started.
struct Context {
    serving: Serving,
    settings: TftpSettings,
}

impl Context {
    fn report(&self, transfer: &Transfer) {
        self.serving.report(transfer);
    }
}

/// Why a transfer ended early: the error to send the client (if any) and
/// what the widget shows.
struct Failure {
    code: Option<u16>,
    reason: String,
}

impl Failure {
    fn send(code: u16, reason: &str) -> Failure {
        Failure {
            code: Some(code),
            reason: reason.into(),
        }
    }

    fn quiet(reason: impl Into<String>) -> Failure {
        Failure {
            code: None,
            reason: reason.into(),
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn transfer(
    context: Context,
    address: Ipv4Addr,
    client: Ipv4Addr,
    peer: SocketAddr,
    direction: Direction,
    file: String,
    options: Vec<(String, String)>,
) {
    let mut record = context.serving.new_transfer(
        client,
        file.clone(),
        match direction {
            Direction::Read => TransferDirection::Download,
            Direction::Write => TransferDirection::Upload,
        },
    );
    let socket = match context
        .serving
        .host
        .bind_udp(SocketAddr::from((address, 0)))
    {
        Ok(socket) => socket,
        Err(error) => {
            tracing::warn!(%error, "could not open a TFTP transfer port");
            return;
        }
    };
    let link = Link {
        socket: socket.as_ref(),
        peer,
        timeout: Duration::from_secs(u64::from(tftp::DEFAULT_TIMEOUT_SECONDS)),
        largest: SMALL_PACKET,
    };
    let result = match direction {
        Direction::Read => send_file(&context, link, &mut record, &file, &options).await,
        Direction::Write => receive_file(&context, link, &mut record, &file, &options).await,
    };
    if let Err(Failure {
        code: Some(code),
        reason,
    }) = &result
    {
        let _ = socket.send_to(&error_packet(*code, reason), peer).await;
    }
    context
        .serving
        .finish(&mut record, result.map_err(|failure| failure.reason));
}

/// The transfer's socket and the client's port.
#[derive(Clone, Copy)]
struct Link<'a> {
    socket: &'a dyn UdpSocket,
    peer: SocketAddr,
    timeout: Duration,
    /// The longest packet the client has reason to send.
    largest: usize,
}

impl Link<'_> {
    /// Sends `packet` until `accept` takes an answer, up to [`ATTEMPTS`]
    /// times. Packets from other ports get an "unknown transfer" error.
    async fn exchange<T>(
        &self,
        packet: &[u8],
        mut accept: impl FnMut(Packet) -> Option<Result<T, Failure>>,
    ) -> Result<T, Failure> {
        let mut buffer = vec![0u8; self.largest];
        for _ in 0..ATTEMPTS {
            self.socket
                .send_to(packet, self.peer)
                .await
                .map_err(|e| Failure::quiet(e.to_string()))?;
            let deadline = tokio::time::Instant::now() + self.timeout;
            loop {
                let received =
                    tokio::time::timeout_at(deadline, self.socket.recv_from(&mut buffer)).await;
                let Ok(received) = received else { break };
                // Longer than anything the client should send: not its own.
                if matches!(&received, Err(e) if e.raw_os_error() == Some(MESSAGE_TOO_LONG)) {
                    continue;
                }
                let (length, from) = received.map_err(|e| Failure::quiet(e.to_string()))?;
                if from != self.peer {
                    let _ = self
                        .socket
                        .send_to(
                            &error_packet(error::UNKNOWN_TRANSFER, "Unknown transfer ID"),
                            from,
                        )
                        .await;
                    continue;
                }
                match Packet::parse(&buffer[..length]) {
                    Some(Packet::Error { message, .. }) => {
                        return Err(Failure::quiet(format!("The client stopped: {message}")));
                    }
                    Some(answer) => {
                        if let Some(done) = accept(answer) {
                            return done;
                        }
                    }
                    None => {}
                }
            }
        }
        Err(Failure::quiet("The client stopped answering"))
    }
}

async fn send_file(
    context: &Context,
    mut link: Link<'_>,
    record: &mut Transfer,
    file: &str,
    options: &[(String, String)],
) -> Result<(), Failure> {
    let parts = tftp::safe_path(file)
        .map_err(|_| Failure::send(error::ACCESS_VIOLATION, "That file name isn't allowed"))?;
    let root = &context.serving.root;
    let (mut reader, size) = context
        .serving
        .files
        .open_file(root, &parts)
        .map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => Failure::send(error::FILE_NOT_FOUND, "File not found"),
            _ => Failure::send(error::ACCESS_VIOLATION, "The file can't be read"),
        })?;
    record.size = Some(size);
    context.report(record);

    let agreed = tftp::agree(options, Some(size));
    link.timeout = Duration::from_secs(u64::from(agreed.timeout_seconds));
    if !agreed.confirmed.is_empty() {
        let oack = Packet::OptionAck {
            options: agreed.confirmed.clone(),
        }
        .encode();
        link.exchange(&oack, |answer| match answer {
            Packet::Ack { block: 0 } => Some(Ok(())),
            _ => None,
        })
        .await?;
    }
    let mut block: u16 = 0;
    let mut last_report = tokio::time::Instant::now();
    let mut chunk = vec![0u8; agreed.block_size];
    loop {
        let length = read_full(reader.as_mut(), &mut chunk)
            .map_err(|_| Failure::send(error::NOT_DEFINED, "The file can't be read"))?;
        block = block.wrapping_add(1);
        let data = Packet::Data {
            block,
            data: chunk[..length].to_vec(),
        }
        .encode();
        link.exchange(&data, |answer| match answer {
            Packet::Ack { block: acked } if acked == block => Some(Ok(())),
            _ => None,
        })
        .await?;
        record.transferred += length as u64;
        if length < agreed.block_size {
            return Ok(());
        }
        if last_report.elapsed() >= PROGRESS_EVERY {
            last_report = tokio::time::Instant::now();
            context.report(record);
        }
    }
}

/// Fills `buffer` unless the file ends first; returns how much was read.
fn read_full(reader: &mut (dyn Read + Send), buffer: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match reader.read(&mut buffer[filled..])? {
            0 => break,
            n => filled += n,
        }
    }
    Ok(filled)
}

async fn receive_file(
    context: &Context,
    mut link: Link<'_>,
    record: &mut Transfer,
    file: &str,
    options: &[(String, String)],
) -> Result<(), Failure> {
    if !context.settings.allow_uploads {
        return Err(Failure::send(
            error::ACCESS_VIOLATION,
            "Uploads are turned off",
        ));
    }
    let parts = tftp::safe_path(file)
        .map_err(|_| Failure::send(error::ACCESS_VIOLATION, "That file name isn't allowed"))?;
    let root = &context.serving.root;
    let mut writer = context
        .serving
        .files
        .create_file(root, &parts, context.settings.allow_overwrite)
        .map_err(|e| match e.kind() {
            io::ErrorKind::AlreadyExists => {
                Failure::send(error::FILE_EXISTS, "The file already exists")
            }
            _ => Failure::send(error::ACCESS_VIOLATION, "The file can't be written"),
        })?;
    let agreed = tftp::agree(options, None);
    record.size = options
        .iter()
        .find(|(name, _)| name == "tsize")
        .and_then(|(_, value)| value.parse().ok())
        .filter(|&size| size > 0);
    context.report(record);
    link.timeout = Duration::from_secs(u64::from(agreed.timeout_seconds));
    // The block after its 4-byte head; one byte more shows it is too long.
    link.largest = SMALL_PACKET.max(agreed.block_size + 5);

    // A failed or stopped upload drops `writer`, which throws the new file
    // away: half a file never replaces a whole one.
    receive_blocks(context, link, record, writer.as_mut(), &agreed).await?;
    writer.keep().map_err(|e| match e.kind() {
        io::ErrorKind::AlreadyExists => {
            Failure::send(error::FILE_EXISTS, "The file already exists")
        }
        _ => Failure::send(error::DISK_FULL, "The file can't be written"),
    })
}

async fn receive_blocks(
    context: &Context,
    link: Link<'_>,
    record: &mut Transfer,
    writer: &mut (dyn Write + Send),
    agreed: &tftp::Agreed,
) -> Result<(), Failure> {
    let mut answer = if agreed.confirmed.is_empty() {
        Packet::Ack { block: 0 }.encode()
    } else {
        Packet::OptionAck {
            options: agreed.confirmed.clone(),
        }
        .encode()
    };
    let mut block: u16 = 0;
    let mut last_report = tokio::time::Instant::now();
    loop {
        let expected = block.wrapping_add(1);
        let data = link
            .exchange(&answer, |packet| match packet {
                Packet::Data { block: got, data } if got == expected => Some(Ok(data)),
                _ => None,
            })
            .await?;
        writer
            .write_all(&data)
            .map_err(|_| Failure::send(error::DISK_FULL, "The file can't be written"))?;
        block = expected;
        record.transferred += data.len() as u64;
        answer = Packet::Ack { block }.encode();
        if data.len() < agreed.block_size {
            link.socket
                .send_to(&answer, link.peer)
                .await
                .map_err(|e| Failure::quiet(e.to_string()))?;
            return Ok(());
        }
        if last_report.elapsed() >= PROGRESS_EVERY {
            last_report = tokio::time::Instant::now();
            context.report(record);
        }
    }
}

fn error_packet(code: u16, message: &str) -> Vec<u8> {
    Packet::Error {
        code,
        message: message.into(),
    }
    .encode()
}
