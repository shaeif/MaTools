//! TFTP Server: serves files from a root folder on one interface (UDP 69).
//! Settings are saved in the `tftp` document.
//!
//! Each transfer runs on its own socket (a new port, as RFC 1350 asks) in a
//! task owned by the server, so stopping the server ends every transfer.
//! Uploads are refused unless allowed, and so is replacing a file; file
//! names are checked to stay inside the root folder.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, UNIX_EPOCH};

use matools_host::Host;
use matools_host::firewall::RuleProtocol;
use matools_host::sockets::UdpSocket;
use matools_netlogic::tftp::{self, Direction, Packet, error};
use matools_protocol::service::Server as ServerName;
use matools_protocol::tftp::{
    TftpSettings, TftpState, Transfer, TransferDirection, TransferStatus,
};
use matools_protocol::{ErrorReply, Event};
use serde::{Deserialize, Serialize};
use tokio::task::JoinSet;

use crate::Service;
use crate::servers::{self, Events, Opening};

const SETTINGS_DOCUMENT: &str = "tftp";
/// Transfers kept for the widget.
const KEPT_TRANSFERS: usize = 20;
/// Sends of one packet before a transfer gives up.
const ATTEMPTS: u32 = 5;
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
        TftpState {
            running,
            settings: self.settings(host),
            address: if running { self.address } else { None },
            transfers: self.transfers.iter().cloned().collect(),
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
    settings: TftpSettings,
) -> Result<TftpState, ErrorReply> {
    let root = settings.root.trim().to_string();
    if !Path::new(&root).is_absolute() && !looks_absolute(&root) {
        return Err(ErrorReply {
            code: "invalid_folder".into(),
            detail: format!("{root} is not a full path"),
        });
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
    tracing::info!(?settings, "TFTP settings saved");
    // Transfers read the settings as they start, so only another interface
    // needs a restart.
    if service.servers.is_running(ServerName::Tftp)
        && previous.is_none_or(|p| p.adapter_id != settings.adapter_id)
    {
        stop(service).await;
        return start(service).await;
    }
    let now = state(service);
    service.publish(Event::TftpChanged(now.clone()));
    Ok(now)
}

/// `C:\…` or `\\server\share\…`, also when checked on another platform.
fn looks_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    (bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\')
        || path.starts_with(r"\\")
}

pub(crate) async fn start(service: &Service) -> Result<TftpState, ErrorReply> {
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
    if !service.host().folder_exists(Path::new(&settings.root)) {
        return Err(ErrorReply {
            code: "root_not_found".into(),
            detail: format!("{} doesn't exist", settings.root),
        });
    }

    servers::stop(service, ServerName::Tftp).await;
    let socket = service
        .host()
        .bind_udp(SocketAddr::from((address, tftp::PORT)))
        .map_err(|error| {
            let code = if error.kind() == io::ErrorKind::AddrInUse {
                "port_in_use"
            } else {
                "start_failed"
            };
            tracing::warn!(%error, %address, "could not open the TFTP port");
            ErrorReply {
                code: code.into(),
                detail: error.to_string(),
            }
        })?;
    service.tftp.lock().address = Some(address);
    let serving = serve(
        socket,
        address,
        service.host_handle(),
        service.events_handle(),
        service.tftp.clone(),
    );
    if let Err(error) = servers::start(
        service,
        ServerName::Tftp,
        Opening {
            protocols: vec![RuleProtocol::Udp(tftp::PORT)],
            address: Some(address),
        },
        serving,
    )
    .await
    {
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

/// Takes requests on port 69 and starts a transfer for each.
async fn serve(
    socket: Box<dyn UdpSocket>,
    address: Ipv4Addr,
    host: Arc<dyn Host>,
    events: Events,
    state: State,
) -> io::Result<()> {
    // Dropped (aborting every transfer) when the server stops.
    let mut transfers = JoinSet::new();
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
                let settings = state.lock().settings(host.as_ref());
                let Some(settings) = settings else { continue };
                tracing::info!(%from, %file, ?direction, "TFTP request");
                transfers.spawn(transfer(
                    Context {
                        host: host.clone(),
                        events: events.clone(),
                        state: state.clone(),
                        settings,
                    },
                    address,
                    *client.ip(),
                    from,
                    direction,
                    file,
                    options,
                ));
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

struct Context {
    host: Arc<dyn Host>,
    events: Events,
    state: State,
    settings: TftpSettings,
}

impl Context {
    fn report(&self, transfer: &Transfer) {
        self.state.lock().record(transfer);
        let _ = self.events.send(Event::TftpTransfer(transfer.clone()));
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
    let id = {
        let mut shared = context.state.lock();
        shared.last_id += 1;
        shared.last_id
    };
    let mut record = Transfer {
        id,
        client,
        file: file.clone(),
        direction: match direction {
            Direction::Read => TransferDirection::Download,
            Direction::Write => TransferDirection::Upload,
        },
        size: None,
        transferred: 0,
        status: TransferStatus::Active,
        error: None,
        started_at: context
            .host
            .now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64),
    };
    let socket = match context.host.bind_udp(SocketAddr::from((address, 0))) {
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
    };
    let result = match direction {
        Direction::Read => send_file(&context, link, &mut record, &file, &options).await,
        Direction::Write => receive_file(&context, link, &mut record, &file, &options).await,
    };
    match result {
        Ok(()) => {
            record.status = TransferStatus::Done;
            tracing::info!(%client, %file, bytes = record.transferred, "TFTP transfer done");
        }
        Err(failure) => {
            if let Some(code) = failure.code {
                let _ = socket
                    .send_to(&error_packet(code, &failure.reason), peer)
                    .await;
            }
            tracing::info!(%client, %file, reason = %failure.reason, "TFTP transfer failed");
            record.status = TransferStatus::Failed;
            record.error = Some(failure.reason);
        }
    }
    context.report(&record);
}

/// The transfer's socket and the client's port.
#[derive(Clone, Copy)]
struct Link<'a> {
    socket: &'a dyn UdpSocket,
    peer: SocketAddr,
    timeout: Duration,
}

impl Link<'_> {
    /// Sends `packet` until `accept` takes an answer, up to [`ATTEMPTS`]
    /// times. Packets from other ports get an "unknown transfer" error.
    async fn exchange<T>(
        &self,
        packet: &[u8],
        mut accept: impl FnMut(Packet) -> Option<Result<T, Failure>>,
    ) -> Result<T, Failure> {
        let mut buffer = vec![0u8; 65_536];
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
    let root = Path::new(&context.settings.root);
    let (mut reader, size) = context
        .host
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
    let root = Path::new(&context.settings.root);
    let mut writer = context
        .host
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

    let result = receive_blocks(context, link, record, writer.as_mut(), &agreed).await;
    let flushed = writer.flush();
    drop(writer);
    match (result, flushed) {
        (Ok(()), Ok(())) => Ok(()),
        (result, flushed) => {
            // Don't leave half a file behind.
            let (name, folders) = parts.split_last().expect("checked parts");
            let folder = folders.iter().fold(root.to_path_buf(), |p, f| p.join(f));
            let _ = context.host.remove_file(&folder, name);
            result.and(
                flushed.map_err(|_| Failure::send(error::DISK_FULL, "The file can't be written")),
            )
        }
    }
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
