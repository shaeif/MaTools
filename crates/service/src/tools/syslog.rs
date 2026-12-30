//! Syslog: a receiver on UDP 514 of one adapter's address. Every message is
//! published as it arrives and kept (the newest [`KEEP`]) so a widget opened
//! later sees what came in while it was closed. Messages can also be saved
//! to files in a chosen folder, with a new file every day, hour or 10 MB,
//! and files older than a chosen number of days deleted.
//!
//! Saving runs as the user who last set it up or started the receiver
//! ([`crate::Caller`]), and never in Windows' own folders.

use std::collections::VecDeque;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, UNIX_EPOCH};

use matools_host::files::FilesAs;
use matools_host::firewall::RuleProtocol;
use matools_host::sockets::UdpSocket;
use matools_host::{Files, Host};
use matools_netlogic::syslog::{self as parse, Severity as ParsedSeverity};
use matools_netlogic::syslog_files::{self as files, LocalTime, Rotation};
use matools_protocol::service::Server;
use matools_protocol::syslog::{
    MessagesReply, NewFile, PORT, SaveSettings, Severity, StartRequest, SyslogMessage, SyslogState,
    WritingFile,
};
use matools_protocol::{ErrorReply, Event};
use serde::{Deserialize, Serialize};

use crate::{Caller, Service};

use crate::servers::{self, Events, Opening};

/// How many messages are kept for widgets that open later.
pub(crate) const KEEP: usize = 5000;

/// "At 10 MB".
const SIZE_LIMIT: u64 = 10 * 1024 * 1024;

const DOCUMENT: &str = "syslog";

/// What Syslog remembers while the service runs.
#[derive(Clone, Default)]
pub(crate) struct State {
    shared: Arc<Mutex<Shared>>,
}

#[derive(Default)]
struct Shared {
    messages: VecDeque<SyslogMessage>,
    last_id: u64,
    /// The address the receiver listens on, while it runs.
    address: Option<Ipv4Addr>,
    /// The `syslog` document, once read.
    settings: Option<Settings>,
    /// The file being written and its size.
    writing: Option<(String, u64)>,
    save_failed: bool,
    /// Whose rights saving has: the last app to set up saving or start the
    /// receiver. None: nobody yet, so nothing is saved.
    saving_as: Option<Arc<FilesAs>>,
    /// The folder last found not to be one of Windows' own.
    checked_folder: Option<String>,
}

/// The `syslog` document: the settings kept between runs.
#[derive(Clone, Serialize, Deserialize)]
struct Settings {
    version: u32,
    adapter_id: Option<String>,
    #[serde(default)]
    saving: SaveSettings,
}

impl Shared {
    /// The settings, read from the document the first time.
    fn settings(&mut self, host: &dyn Host) -> &mut Settings {
        self.settings.get_or_insert_with(|| {
            host.load(DOCUMENT)
                .ok()
                .flatten()
                .and_then(|document| serde_json::from_str(&document).ok())
                .unwrap_or(Settings {
                    version: 1,
                    adapter_id: None,
                    saving: SaveSettings::default(),
                })
        })
    }

    fn save_settings(&mut self, host: &dyn Host) {
        let document =
            serde_json::to_string_pretty(self.settings(host)).expect("syslog settings serialise");
        if let Err(error) = host.save(DOCUMENT, &document) {
            tracing::warn!(%error, "could not save the syslog settings");
        }
    }
}

impl State {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().expect("syslog")
    }
}

pub(crate) fn state(service: &Service) -> SyslogState {
    let running = service.servers.is_running(Server::Syslog);
    let mut shared = service.syslog.lock();
    let settings = shared.settings(service.host()).clone();
    let writing = match &shared.writing {
        Some((name, size)) if settings.saving.enabled => Some(WritingFile {
            name: name.clone(),
            size: *size,
        }),
        _ => None,
    };
    let save_failed = shared.save_failed && settings.saving.enabled;
    SyslogState {
        running,
        adapter_id: settings.adapter_id,
        address: if running { shared.address } else { None },
        saving: settings.saving,
        writing,
        save_failed,
    }
}

pub(crate) async fn start(
    service: &Service,
    caller: &Caller,
    request: StartRequest,
) -> Result<SyslogState, ErrorReply> {
    let adapter = crate::tools::ip_config::adapters(service)
        .await?
        .adapters
        .into_iter()
        .find(|a| a.id == request.adapter_id)
        .ok_or_else(|| ErrorReply {
            code: "adapter_not_found".into(),
            detail: format!("no adapter {}", request.adapter_id),
        })?;
    let address = adapter
        .addresses
        .first()
        .map(|a| a.address)
        .ok_or_else(|| ErrorReply {
            code: "no_address".into(),
            detail: format!("{} has no IPv4 address", adapter.name),
        })?;

    servers::stop(service, Server::Syslog).await;
    // An app whose user is unknown still gets messages, but saving keeps
    // the rights it had.
    if let Ok(files) = caller.files(service) {
        service.syslog.lock().saving_as = Some(files);
    }
    servers::before_opening(
        service,
        Server::Syslog,
        &Opening {
            protocols: vec![RuleProtocol::Udp(PORT)],
            interface: Some(adapter.name.clone()),
        },
    )
    .await?;
    let socket = service
        .host()
        .bind_udp(SocketAddr::from((address, PORT)))
        .map_err(|error| {
            let code = if error.kind() == io::ErrorKind::AddrInUse {
                "port_in_use"
            } else {
                "start_failed"
            };
            tracing::warn!(%error, %address, "could not open the syslog port");
            ErrorReply {
                code: code.into(),
                detail: error.to_string(),
            }
        })?;
    let receiving = receive(
        socket,
        service.host_handle(),
        service.events_handle(),
        service.syslog.clone(),
    );
    servers::start(
        service,
        Server::Syslog,
        Opening {
            protocols: vec![RuleProtocol::Udp(PORT)],
            interface: Some(adapter.name.clone()),
        },
        receiving,
    )
    .await?;
    {
        let host = service.host();
        let mut shared = service.syslog.lock();
        shared.address = Some(address);
        shared.settings(host).adapter_id = Some(request.adapter_id);
        shared.save_settings(host);
        delete_expired(host, &mut shared);
    }
    Ok(state(service))
}

pub(crate) async fn stop(service: &Service) -> SyslogState {
    servers::stop(service, Server::Syslog).await;
    state(service)
}

pub(crate) fn set_saving(
    service: &Service,
    caller: &Caller,
    saving: SaveSettings,
) -> Result<SyslogState, ErrorReply> {
    let saving = SaveSettings {
        folder: saving.folder.trim().to_string(),
        ..saving
    };
    if !is_full_windows_path(&saving.folder) {
        return Err(ErrorReply {
            code: "invalid_folder".into(),
            detail: format!("{:?} is not a full path", saving.folder),
        });
    }
    if saving.keep_days == Some(0) {
        return Err(ErrorReply {
            code: "invalid_settings".into(),
            detail: "files are kept for at least a day".into(),
        });
    }
    let files = caller.files(service)?;
    if saving.enabled && files.system_folder(Path::new(&saving.folder)) {
        return Err(system_folder(&saving.folder));
    }
    {
        let host = service.host();
        let mut shared = service.syslog.lock();
        shared.saving_as = Some(files);
        shared.checked_folder = None;
        let before = shared.settings(host).saving.clone();
        if before.folder != saving.folder || before.new_file != saving.new_file {
            shared.writing = None;
        }
        shared.save_failed = false;
        tracing::info!(enabled = saving.enabled, folder = %saving.folder, new_file = ?saving.new_file, keep_days = ?saving.keep_days, "syslog saving changed");
        shared.settings(host).saving = saving;
        shared.save_settings(host);
        delete_expired(host, &mut shared);
    }
    Ok(state(service))
}

/// The SID of the user Syslog saves as (None: the service's own rights, or
/// nobody yet), to save as them again after an update.
pub(crate) fn saving_as(service: &Service) -> Option<String> {
    let shared = service.syslog.lock();
    let files = shared.saving_as.as_ref()?;
    files.user().map(|user| user.sid().to_string())
}

pub(crate) fn messages(service: &Service) -> MessagesReply {
    MessagesReply {
        messages: service.syslog.lock().messages.iter().cloned().collect(),
    }
}

/// Receives until the socket fails or the server is stopped (the task is
/// dropped, closing the socket).
async fn receive(
    socket: Box<dyn UdpSocket>,
    host: Arc<dyn Host>,
    events: Events,
    state: State,
) -> io::Result<()> {
    let mut buffer = vec![0u8; 65_536];
    loop {
        let (length, from) = socket.recv_from(&mut buffer).await?;
        let parsed = parse::parse(&buffer[..length]);
        let received_at = host
            .now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        let message = {
            let mut shared = state.lock();
            shared.last_id += 1;
            let message = SyslogMessage {
                id: shared.last_id,
                received_at,
                from: from.ip(),
                device: parsed.hostname.unwrap_or_else(|| from.ip().to_string()),
                severity: severity(parsed.severity),
                facility: parsed.facility,
                text: parsed.text,
            };
            if shared.messages.len() == KEEP {
                shared.messages.pop_front();
            }
            shared.messages.push_back(message.clone());
            save(host.as_ref(), &mut shared, &message);
            message
        };
        let _ = events.send(Event::SyslogMessage(message));
    }
}

/// The error for a folder in Windows' own folders.
fn system_folder(folder: &str) -> ErrorReply {
    ErrorReply {
        code: "system_folder".into(),
        detail: format!("{folder} is in or holds Windows' own folders"),
    }
}

/// Whose rights to save with, once the folder is known not to be one of
/// Windows' own. Reports (once) why not.
fn saving_files(shared: &mut Shared, folder: &str) -> Option<Arc<FilesAs>> {
    let refused = |shared: &mut Shared, reason: &str| {
        if !shared.save_failed {
            tracing::warn!(%folder, reason, "not saving syslog messages");
        }
        shared.save_failed = true;
        None
    };
    let Some(files) = shared.saving_as.clone() else {
        return refused(shared, "no app has set up saving since the service started");
    };
    if shared.checked_folder.as_deref() != Some(folder) {
        if files.system_folder(Path::new(folder)) {
            return refused(shared, "the folder is in or holds Windows' own folders");
        }
        shared.checked_folder = Some(folder.to_string());
    }
    Some(files)
}

/// Writes a message to the current file, if saving is on, starting a new
/// file (and deleting expired ones) when it's time.
fn save(host: &dyn Host, shared: &mut Shared, message: &SyslogMessage) {
    let saving = shared.settings(host).saving.clone();
    if !saving.enabled {
        return;
    }
    let Some(files) = saving_files(shared, &saving.folder) else {
        return;
    };
    let offset = host.utc_offset_seconds();
    let received = LocalTime::at(
        UNIX_EPOCH + Duration::from_millis(message.received_at),
        offset,
    );
    let current = shared.writing.as_ref().map(|(n, s)| (n.as_str(), *s));
    let name = files::file_for(rotation(saving.new_file), received, current);
    let new_file = current.is_none_or(|(n, _)| n != name);
    let line = files::line(
        received,
        &message.from.to_string(),
        &message.device,
        severity_name(message.severity),
        &message.text,
    );
    match files.append_to_file(Path::new(&saving.folder), &name, line.as_bytes()) {
        Ok(size) => {
            shared.writing = Some((name, size));
            shared.save_failed = false;
        }
        Err(error) => {
            if !shared.save_failed {
                tracing::warn!(%error, folder = %saving.folder, "could not save a syslog message");
            }
            shared.save_failed = true;
        }
    }
    if new_file {
        delete_expired(host, shared);
    }
}

/// Deletes saved files older than the period to keep them, if saving is on.
fn delete_expired(host: &dyn Host, shared: &mut Shared) {
    let saving = shared.settings(host).saving.clone();
    let (true, Some(keep_days)) = (saving.enabled, saving.keep_days) else {
        return;
    };
    let Some(files_as) = saving_files(shared, &saving.folder) else {
        return;
    };
    let folder = Path::new(&saving.folder);
    let listed = match files_as.list_files(folder) {
        Ok(listed) => listed,
        Err(error) => {
            tracing::warn!(%error, folder = %saving.folder, "could not list the syslog folder");
            return;
        }
    };
    let listed: Vec<_> = listed.into_iter().map(|f| (f.name, f.modified)).collect();
    let current = shared.writing.as_ref().map(|(name, _)| name.as_str());
    for name in files::expired(&listed, keep_days, host.now(), current) {
        match files_as.remove_file(folder, name) {
            Ok(()) => tracing::info!(file = name, "deleted an old syslog file"),
            Err(error) => {
                tracing::warn!(%error, file = name, "could not delete an old syslog file")
            }
        }
    }
}

/// `C:\Logs` or `\\server\share\logs`.
pub(super) fn is_full_windows_path(folder: &str) -> bool {
    let bytes = folder.as_bytes();
    let drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/');
    drive || folder.starts_with(r"\\")
}

fn rotation(new_file: NewFile) -> Rotation {
    match new_file {
        NewFile::EveryDay => Rotation::Daily,
        NewFile::EveryHour => Rotation::Hourly,
        NewFile::At10Mb => Rotation::Size(SIZE_LIMIT),
        NewFile::Never => Rotation::Never,
    }
}

fn severity_name(severity: Severity) -> &'static str {
    match severity {
        Severity::Emergency => "emergency",
        Severity::Alert => "alert",
        Severity::Critical => "critical",
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Notice => "notice",
        Severity::Info => "info",
        Severity::Debug => "debug",
    }
}

fn severity(severity: ParsedSeverity) -> Severity {
    match severity {
        ParsedSeverity::Emergency => Severity::Emergency,
        ParsedSeverity::Alert => Severity::Alert,
        ParsedSeverity::Critical => Severity::Critical,
        ParsedSeverity::Error => Severity::Error,
        ParsedSeverity::Warning => Severity::Warning,
        ParsedSeverity::Notice => Severity::Notice,
        ParsedSeverity::Info => Severity::Info,
        ParsedSeverity::Debug => Severity::Debug,
    }
}
