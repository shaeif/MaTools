//! Syslog: a receiver on UDP 514 of one adapter's address. Every message is
//! published as it arrives and kept (the newest [`KEEP`]) so a widget opened
//! later sees what came in while it was closed.

use std::collections::VecDeque;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

use matools_host::Host;
use matools_host::firewall::RuleProtocol;
use matools_host::sockets::UdpSocket;
use matools_netlogic::syslog::{self as parse, Severity as ParsedSeverity};
use matools_protocol::service::Server;
use matools_protocol::syslog::{
    MessagesReply, PORT, Severity, StartRequest, SyslogMessage, SyslogState,
};
use matools_protocol::{ErrorReply, Event};
use serde::{Deserialize, Serialize};

use crate::Service;
use crate::servers::{self, Events, Opening};

/// How many messages are kept for widgets that open later.
pub(crate) const KEEP: usize = 5000;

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
}

/// The `syslog` document: the settings kept between runs.
#[derive(Serialize, Deserialize)]
struct Settings {
    version: u32,
    adapter_id: Option<String>,
}

pub(crate) fn state(service: &Service) -> SyslogState {
    let running = service.servers.is_running(Server::Syslog);
    let address = if running {
        service.syslog.shared.lock().expect("syslog").address
    } else {
        None
    };
    SyslogState {
        running,
        adapter_id: settings(service.host()).adapter_id,
        address,
    }
}

pub(crate) async fn start(
    service: &Service,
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
            protocol: RuleProtocol::Udp(PORT),
            address,
        },
        receiving,
    )
    .await?;
    service.syslog.shared.lock().expect("syslog").address = Some(address);
    save_settings(
        service.host(),
        &Settings {
            version: 1,
            adapter_id: Some(request.adapter_id),
        },
    );
    Ok(state(service))
}

pub(crate) async fn stop(service: &Service) -> SyslogState {
    servers::stop(service, Server::Syslog).await;
    state(service)
}

pub(crate) fn messages(service: &Service) -> MessagesReply {
    MessagesReply {
        messages: service
            .syslog
            .shared
            .lock()
            .expect("syslog")
            .messages
            .iter()
            .cloned()
            .collect(),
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
            let mut shared = state.shared.lock().expect("syslog");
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
            message
        };
        let _ = events.send(Event::SyslogMessage(message));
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

fn settings(host: &dyn Host) -> Settings {
    host.load(DOCUMENT)
        .ok()
        .flatten()
        .and_then(|document| serde_json::from_str(&document).ok())
        .unwrap_or(Settings {
            version: 1,
            adapter_id: None,
        })
}

fn save_settings(host: &dyn Host, settings: &Settings) {
    let document = serde_json::to_string_pretty(settings).expect("syslog settings serialise");
    if let Err(error) = host.save(DOCUMENT, &document) {
        tracing::warn!(%error, "could not save the syslog settings");
    }
}
