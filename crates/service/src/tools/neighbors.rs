//! Neighbor Discovery: listens on one adapter for the announcements
//! switches and other devices send (through Npcap, and MNDP on UDP 5678
//! through an ordinary socket, so MikroTiks are heard even without Npcap),
//! and keeps the table of
//! neighbors heard, merged across protocols and expired after their time to
//! live. It is one of the service's servers, so it keeps listening when the
//! widget is closed. While listening it can also announce this PC by LLDP,
//! so the switch shows it on its port. The adapter, protocols and whether to
//! announce are kept in the `neighbors` document.

use std::collections::BTreeSet;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, UNIX_EPOCH};

use matools_host::Host;
use matools_host::firewall::RuleProtocol;
use matools_host::frames::Capture;
use matools_host::sockets::UdpSocket;
use matools_netlogic::neighbors::lldp::{self, ThisPc};
use matools_netlogic::neighbors::{self, Neighbor as Heard, Protocol as Kind, Table, mndp};
use matools_protocol::neighbors::{
    AnnounceRequest, DEFAULT_PROTOCOLS, Neighbor, NeighborsState, Protocol, ProtocolsRequest,
    StartRequest,
};
use matools_protocol::service::Server;
use matools_protocol::{ErrorReply, Event};
use serde::{Deserialize, Serialize};

use crate::Service;
use crate::servers::{self, Events, Opening};

const DOCUMENT: &str = "neighbors";
/// How often neighbors past their time to live are dropped.
const EXPIRE_EVERY: Duration = Duration::from_secs(1);

#[derive(Clone, Default)]
pub(crate) struct State {
    shared: Arc<Mutex<Shared>>,
}

#[derive(Default)]
struct Shared {
    table: Table,
    /// The `neighbors` document once read.
    settings: Option<Settings>,
    listening: bool,
    error: Option<String>,
    /// While listening with Npcap: the adapter, and this PC as announced.
    announcer: Option<Announcer>,
}

#[derive(Clone)]
struct Announcer {
    adapter_id: String,
    pc: ThisPc,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Settings {
    version: u32,
    adapter_id: Option<String>,
    protocols: Vec<Protocol>,
    #[serde(default)]
    announce: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            version: 1,
            adapter_id: None,
            protocols: DEFAULT_PROTOCOLS.to_vec(),
            announce: false,
        }
    }
}

impl State {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().expect("neighbors")
    }
}

impl Shared {
    fn settings(&mut self, host: &dyn Host) -> &mut Settings {
        self.settings.get_or_insert_with(|| {
            host.load(DOCUMENT)
                .ok()
                .flatten()
                .and_then(|d| serde_json::from_str(&d).ok())
                .unwrap_or_default()
        })
    }

    /// Adds what a neighbor announced, if its protocol is on.
    fn hear(&mut self, host: &dyn Host, announcement: neighbors::Announcement) -> bool {
        let protocol = protocol(announcement.protocol);
        if !self.settings(host).protocols.contains(&protocol) {
            return false;
        }
        // Npcap also captures what this PC sends.
        if self
            .announcer
            .as_ref()
            .is_some_and(|a| a.pc.mac == announcement.source)
        {
            return false;
        }
        self.table.hear(announcement, now_ms(host));
        true
    }

    fn snapshot(&mut self, host: &dyn Host) -> NeighborsState {
        self.table.expire(now_ms(host));
        let settings = self.settings(host).clone();
        NeighborsState {
            npcap: host.npcap_installed(),
            listening: self.listening,
            adapter_id: settings.adapter_id,
            protocols: settings.protocols,
            announce: settings.announce,
            neighbors: self.table.neighbors().iter().map(neighbor).collect(),
            error: self.error.clone(),
        }
    }
}

fn save(host: &dyn Host, settings: &Settings) {
    let document = serde_json::to_string(settings).expect("neighbors settings serialise");
    if let Err(error) = host.save(DOCUMENT, &document) {
        tracing::warn!(%error, "could not save the Neighbor Discovery settings");
    }
}

pub(crate) fn state(service: &Service) -> NeighborsState {
    service.neighbors.lock().snapshot(service.host())
}

pub(crate) async fn start(
    service: &Service,
    request: StartRequest,
) -> Result<NeighborsState, ErrorReply> {
    let adapter = crate::tools::ip_config::adapters(service)
        .await?
        .adapters
        .into_iter()
        .find(|a| a.id.eq_ignore_ascii_case(&request.adapter_id))
        .ok_or_else(|| ErrorReply {
            code: "adapter_not_found".into(),
            detail: format!("no adapter {}", request.adapter_id),
        })?;
    let adapter_id = adapter.id;
    // MNDP is heard on the adapter's address; with none, on every adapter.
    let address = adapter.addresses.first().map(|a| a.address);
    servers::stop(service, Server::Neighbors).await;
    let previous = service.neighbors.lock().announcer.take();
    if let Some(previous) = previous
        && previous.adapter_id != adapter_id
    {
        forget_this_pc(service, previous).await;
    }
    let capture = if service.host().npcap_installed() {
        let host = service.host_handle();
        let adapter_id = adapter_id.clone();
        let capture = tokio::task::spawn_blocking(move || host.capture_frames(&adapter_id))
            .await
            .unwrap_or_else(|error| Err(io::Error::other(error)))
            .map_err(|error| ErrorReply {
                code: if error.kind() == io::ErrorKind::NotFound {
                    "npcap_missing".into()
                } else {
                    "capture_failed".into()
                },
                detail: error.to_string(),
            })?;
        Some(capture)
    } else {
        None
    };
    servers::before_opening(
        service,
        Server::Neighbors,
        &Opening {
            protocols: vec![RuleProtocol::Udp(mndp::PORT)],
            interface: Some(adapter.name.clone()),
        },
    )
    .await?;
    let local = SocketAddr::from((address.unwrap_or(Ipv4Addr::UNSPECIFIED), mndp::PORT));
    let (socket, note) = match service.host().bind_udp(local) {
        Ok(socket) => (Some(socket), None),
        Err(error) if capture.is_none() => {
            return Err(ErrorReply {
                code: if error.kind() == io::ErrorKind::AddrInUse {
                    "mndp_port_in_use".into()
                } else {
                    "listen_failed".into()
                },
                detail: error.to_string(),
            });
        }
        Err(error) => {
            tracing::warn!(%error, "could not listen for MNDP");
            (
                None,
                Some(format!(
                    "MikroTik neighbors (MNDP) can't be heard: another program is using UDP port {}.",
                    mndp::PORT
                )),
            )
        }
    };
    {
        let host = service.host();
        let mut shared = service.neighbors.lock();
        let settings = shared.settings(host);
        if settings.adapter_id.as_deref() != Some(adapter_id.as_str()) {
            settings.adapter_id = Some(adapter_id.clone());
            let settings = settings.clone();
            save(host, &settings);
            // Those neighbors are on another link.
            shared.table.clear();
        }
        shared.listening = true;
        shared.error = note;
        // Announcing needs Npcap, and the adapter's MAC to send from.
        shared.announcer = capture
            .as_ref()
            .and(adapter.mac.as_deref().and_then(parse_mac))
            .map(|mac| Announcer {
                adapter_id: adapter_id.clone(),
                pc: ThisPc {
                    mac,
                    name: host
                        .computer_name()
                        .unwrap_or_else(|_| "MaTools".to_string()),
                    port_description: adapter.name.clone(),
                    address,
                },
            });
    }
    let opening = Opening {
        protocols: if socket.is_some() {
            vec![RuleProtocol::Udp(mndp::PORT)]
        } else {
            Vec::new()
        },
        interface: Some(adapter.name.clone()),
    };
    let listening = listen(
        capture,
        socket,
        service.neighbors.clone(),
        service.host_handle(),
        service.events_handle(),
    );
    if let Err(error) = servers::start(service, Server::Neighbors, opening, listening).await {
        service.neighbors.lock().listening = false;
        return Err(error);
    }
    tracing::info!(%adapter_id, "listening for neighbors");
    Ok(publish(service))
}

pub(crate) async fn stop(service: &Service) -> NeighborsState {
    servers::stop(service, Server::Neighbors).await;
    let announcer = {
        let mut shared = service.neighbors.lock();
        shared.listening = false;
        shared.announcer.take()
    };
    if let Some(announcer) = announcer {
        forget_this_pc(service, announcer).await;
    }
    publish(service)
}

pub(crate) async fn set_announce(service: &Service, request: AnnounceRequest) -> NeighborsState {
    let announcer = {
        let host = service.host();
        let mut shared = service.neighbors.lock();
        let settings = shared.settings(host);
        let changed = settings.announce != request.on;
        settings.announce = request.on;
        let settings = settings.clone();
        save(host, &settings);
        if changed && shared.listening {
            shared.announcer.clone()
        } else {
            None
        }
    };
    if let Some(announcer) = announcer {
        let frame = if request.on {
            lldp::announcement(&announcer.pc)
        } else {
            lldp::shutdown(&announcer.pc)
        };
        if let Err(error) = send(service.host_handle(), &announcer.adapter_id, frame).await {
            service.neighbors.lock().error = Some(announce_failed(&error));
        }
    }
    publish(service)
}

/// Tells the switch to forget this PC, if it was being announced.
async fn forget_this_pc(service: &Service, announcer: Announcer) {
    let announcing = {
        let host = service.host();
        service.neighbors.lock().settings(host).announce
    };
    if announcing {
        let frame = lldp::shutdown(&announcer.pc);
        if let Err(error) = send(service.host_handle(), &announcer.adapter_id, frame).await {
            tracing::warn!(%error, "could not tell the switch to forget this PC");
        }
    }
}

async fn send(host: Arc<dyn Host>, adapter_id: &str, frame: Vec<u8>) -> io::Result<()> {
    let adapter_id = adapter_id.to_string();
    tokio::task::spawn_blocking(move || host.send_frame(&adapter_id, &frame))
        .await
        .unwrap_or_else(|error| Err(io::Error::other(error)))
}

fn announce_failed(error: &io::Error) -> String {
    format!("This PC could not be announced: {error}")
}

/// `3C-7C-3F-11-22-33` (or with colons).
fn parse_mac(text: &str) -> Option<[u8; 6]> {
    let bytes: Vec<u8> = text
        .split(['-', ':'])
        .map(|part| u8::from_str_radix(part, 16).ok())
        .collect::<Option<_>>()?;
    bytes.try_into().ok()
}

pub(crate) fn set_protocols(service: &Service, request: ProtocolsRequest) -> NeighborsState {
    let wanted: BTreeSet<Protocol> = request.protocols.into_iter().collect();
    {
        let host = service.host();
        let mut shared = service.neighbors.lock();
        let settings = shared.settings(host);
        settings.protocols = wanted.iter().copied().collect();
        let settings = settings.clone();
        save(host, &settings);
        for protocol in [
            Protocol::Lldp,
            Protocol::Cdp,
            Protocol::Edp,
            Protocol::Fdp,
            Protocol::Mndp,
            Protocol::Sonmp,
        ] {
            if !wanted.contains(&protocol) {
                shared.table.forget(kind(protocol));
            }
        }
    }
    publish(service)
}

fn publish(service: &Service) -> NeighborsState {
    let now = state(service);
    service.publish(Event::NeighborsChanged(now.clone()));
    now
}

/// Hears frames until the capture ends (and MNDP datagrams until the
/// socket fails), dropping neighbors as they expire.
async fn listen(
    mut capture: Option<Capture>,
    mut socket: Option<Box<dyn UdpSocket>>,
    state: State,
    host: Arc<dyn Host>,
    events: Events,
) -> io::Result<()> {
    let mut expiry = tokio::time::interval(EXPIRE_EVERY);
    let mut announcing = tokio::time::interval(Duration::from_secs(lldp::ANNOUNCE_EVERY_SECONDS));
    let publish = |shared: &mut Shared| {
        let now = shared.snapshot(host.as_ref());
        let _ = events.send(Event::NeighborsChanged(now));
    };
    loop {
        tokio::select! {
            frame = next_frame(&mut capture) => {
                let Some(frame) = frame else {
                    let mut shared = state.lock();
                    shared.listening = false;
                    shared.error = Some("The adapter stopped delivering frames.".into());
                    publish(&mut shared);
                    return Err(io::Error::other("the capture ended"));
                };
                let Some(announcement) = neighbors::decode(&frame) else {
                    continue;
                };
                let mut shared = state.lock();
                if shared.hear(host.as_ref(), announcement) {
                    publish(&mut shared);
                }
            }
            datagram = next_datagram(socket.as_deref()) => {
                let (data, from) = match datagram {
                    Ok(datagram) => datagram,
                    Err(error) => {
                        tracing::warn!(%error, "MNDP listening failed");
                        socket = None;
                        let mut shared = state.lock();
                        shared.error = Some(format!("MikroTik neighbors (MNDP) can't be heard: {error}"));
                        if capture.is_none() {
                            shared.listening = false;
                            publish(&mut shared);
                            return Err(error);
                        }
                        publish(&mut shared);
                        continue;
                    }
                };
                let Some(announcement) = mndp::decode(&data, Some(from.ip())) else {
                    continue;
                };
                let mut shared = state.lock();
                if shared.hear(host.as_ref(), announcement) {
                    publish(&mut shared);
                }
            }
            _ = announcing.tick() => {
                let announcer = {
                    let mut shared = state.lock();
                    let on = shared.settings(host.as_ref()).announce;
                    shared.announcer.clone().filter(|_| on)
                };
                if let Some(announcer) = announcer {
                    let frame = lldp::announcement(&announcer.pc);
                    if let Err(error) = send(host.clone(), &announcer.adapter_id, frame).await {
                        let mut shared = state.lock();
                        shared.error = Some(announce_failed(&error));
                        publish(&mut shared);
                    }
                }
            }
            _ = expiry.tick() => {
                let mut shared = state.lock();
                if shared.table.expire(now_ms(host.as_ref())) {
                    publish(&mut shared);
                }
            }
        }
    }
}

/// The next captured frame; never, without a capture.
async fn next_frame(capture: &mut Option<Capture>) -> Option<Vec<u8>> {
    match capture {
        Some(capture) => capture.frames.recv().await,
        None => std::future::pending().await,
    }
}

/// The next datagram on the MNDP port; never, without the socket.
async fn next_datagram(socket: Option<&dyn UdpSocket>) -> io::Result<(Vec<u8>, SocketAddr)> {
    let Some(socket) = socket else {
        return std::future::pending().await;
    };
    let mut buffer = vec![0; 2048];
    let (length, from) = socket.recv_from(&mut buffer).await?;
    buffer.truncate(length);
    Ok((buffer, from))
}

fn now_ms(host: &dyn Host) -> u64 {
    host.now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn protocol(kind: Kind) -> Protocol {
    match kind {
        Kind::Lldp => Protocol::Lldp,
        Kind::Cdp => Protocol::Cdp,
        Kind::Edp => Protocol::Edp,
        Kind::Fdp => Protocol::Fdp,
        Kind::Mndp => Protocol::Mndp,
        Kind::Sonmp => Protocol::Sonmp,
    }
}

fn kind(protocol: Protocol) -> Kind {
    match protocol {
        Protocol::Lldp => Kind::Lldp,
        Protocol::Cdp => Kind::Cdp,
        Protocol::Edp => Kind::Edp,
        Protocol::Fdp => Kind::Fdp,
        Protocol::Mndp => Kind::Mndp,
        Protocol::Sonmp => Kind::Sonmp,
    }
}

fn neighbor(heard: &Heard) -> Neighbor {
    let d = &heard.details;
    Neighbor {
        id: heard.id.clone(),
        mac: d
            .source
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<Vec<_>>()
            .join(":"),
        chassis: d.chassis.clone(),
        name: d.name.clone(),
        port: d.port.clone(),
        port_description: d.port_description.clone(),
        management: d.management.clone(),
        native_vlan: d.native_vlan,
        voice_vlan: d.voice_vlan,
        platform: d.platform.clone(),
        software: d.software.clone(),
        capabilities: d.capabilities.iter().map(|c| c.to_string()).collect(),
        full_duplex: d.full_duplex,
        speed_mbps: d.speed_mbps,
        poe: d.poe.clone(),
        location: d.location.clone(),
        protocols: heard.protocols.iter().copied().map(protocol).collect(),
        last_heard_ms: heard.last_heard_ms,
        expires_ms: heard.expires_ms,
    }
}
