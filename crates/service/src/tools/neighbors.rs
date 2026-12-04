//! Neighbor Discovery: listens on one adapter for the announcements
//! switches and other devices send (through Npcap), and keeps the table of
//! neighbors heard, merged across protocols and expired after their time to
//! live. It is one of the service's servers, so it keeps listening when the
//! widget is closed. The adapter and protocols are kept in the `neighbors`
//! document.

use std::collections::BTreeSet;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, UNIX_EPOCH};

use matools_host::Host;
use matools_host::frames::Capture;
use matools_netlogic::neighbors::{self, Neighbor as Heard, Protocol as Kind, Table};
use matools_protocol::neighbors::{
    DEFAULT_PROTOCOLS, Neighbor, NeighborsState, Protocol, ProtocolsRequest, StartRequest,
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Settings {
    version: u32,
    adapter_id: Option<String>,
    protocols: Vec<Protocol>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            version: 1,
            adapter_id: None,
            protocols: DEFAULT_PROTOCOLS.to_vec(),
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

    fn snapshot(&mut self, host: &dyn Host) -> NeighborsState {
        self.table.expire(now_ms(host));
        let settings = self.settings(host).clone();
        NeighborsState {
            npcap: host.npcap_installed(),
            listening: self.listening,
            adapter_id: settings.adapter_id,
            protocols: settings.protocols,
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
    let adapter_id = crate::tools::ip_config::adapters(service)
        .await?
        .adapters
        .into_iter()
        .find(|a| a.id.eq_ignore_ascii_case(&request.adapter_id))
        .map(|a| a.id)
        .ok_or_else(|| ErrorReply {
            code: "adapter_not_found".into(),
            detail: format!("no adapter {}", request.adapter_id),
        })?;
    if !service.host().npcap_installed() {
        return Err(ErrorReply {
            code: "npcap_missing".into(),
            detail: "Npcap is not installed".into(),
        });
    }
    servers::stop(service, Server::Neighbors).await;
    let host = service.host_handle();
    let capture = {
        let adapter_id = adapter_id.clone();
        tokio::task::spawn_blocking(move || host.capture_frames(&adapter_id))
            .await
            .unwrap_or_else(|error| Err(io::Error::other(error)))
    }
    .map_err(|error| ErrorReply {
        code: if error.kind() == io::ErrorKind::NotFound {
            "npcap_missing".into()
        } else {
            "capture_failed".into()
        },
        detail: error.to_string(),
    })?;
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
        shared.error = None;
    }
    let listening = listen(
        capture,
        service.neighbors.clone(),
        service.host_handle(),
        service.events_handle(),
    );
    if let Err(error) = servers::start(
        service,
        Server::Neighbors,
        Opening {
            protocols: Vec::new(),
            address: None,
        },
        listening,
    )
    .await
    {
        service.neighbors.lock().listening = false;
        return Err(error);
    }
    tracing::info!(%adapter_id, "listening for neighbors");
    Ok(publish(service))
}

pub(crate) async fn stop(service: &Service) -> NeighborsState {
    servers::stop(service, Server::Neighbors).await;
    service.neighbors.lock().listening = false;
    publish(service)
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

/// Hears frames until the capture ends, dropping neighbors as they expire.
async fn listen(
    mut capture: Capture,
    state: State,
    host: Arc<dyn Host>,
    events: Events,
) -> io::Result<()> {
    let mut expiry = tokio::time::interval(EXPIRE_EVERY);
    let publish = |shared: &mut Shared| {
        let now = shared.snapshot(host.as_ref());
        let _ = events.send(Event::NeighborsChanged(now));
    };
    loop {
        tokio::select! {
            frame = capture.frames.recv() => {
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
                let protocol = protocol(announcement.protocol);
                if !shared.settings(host.as_ref()).protocols.contains(&protocol) {
                    continue;
                }
                shared.table.hear(announcement, now_ms(host.as_ref()));
                publish(&mut shared);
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
