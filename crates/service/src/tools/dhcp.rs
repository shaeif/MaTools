//! DHCP Server: serves addresses from a pool on one interface (UDP 67 of
//! that interface's address). Settings are saved in the `dhcp` document and
//! leases in `dhcp-leases`, so clients keep their addresses across a restart
//! of the service or the PC.
//!
//! Before starting, the server checks for a Foreign DHCP server: it
//! broadcasts a DISCOVER from the interface's client port and listens for
//! anyone else's OFFER. If one answers, it doesn't start until asked to
//! "start anyway".

use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, UNIX_EPOCH};

use matools_host::Host;
use matools_host::firewall::RuleProtocol;
use matools_host::sockets::UdpSocket;
use matools_netlogic::dhcp::options::{self, Kind};
use matools_netlogic::dhcp::packet::{CLIENT_PORT, MessageType, Packet, SERVER_PORT};
use matools_netlogic::dhcp::probe;
use matools_netlogic::dhcp::server::{Config, Lease, Reservation, Server};
use matools_netlogic::subnet::{self, Subnet};
use matools_protocol::dhcp::{
    DhcpSettings, DhcpState, LeaseInfo, LeasesReply, OptionKind, Reservation as SavedReservation,
};
use matools_protocol::service::Server as ServerName;
use matools_protocol::{ErrorReply, Event};
use serde::{Deserialize, Serialize};

use crate::Service;
use crate::servers::{self, Events, Opening};

const SETTINGS_DOCUMENT: &str = "dhcp";
const LEASES_DOCUMENT: &str = "dhcp-leases";
/// How long the check listens for a Foreign DHCP server. Servers answer a
/// DISCOVER within a few hundred milliseconds.
const PROBE_WAIT: Duration = Duration::from_secs(2);

/// What the DHCP Server remembers while the service runs.
#[derive(Clone, Default)]
pub(crate) struct State {
    shared: Arc<Mutex<Shared>>,
}

#[derive(Default)]
struct Shared {
    /// The `dhcp` document once read (`Some(None)`: never saved).
    settings: Option<Option<DhcpSettings>>,
    /// The leases once read, while the server is stopped.
    leases: Option<Vec<Lease>>,
    /// The server's decisions and leases, while it runs.
    engine: Option<Server>,
    /// The address it answers from, while it runs.
    address: Option<Ipv4Addr>,
    /// The Foreign DHCP server the last check found.
    foreign: Option<Ipv4Addr>,
    /// The MAC of the device most recently given an address.
    last_client: Option<String>,
    /// How long the check listens; [`PROBE_WAIT`] unless a test shortens it.
    probe_wait: Option<Duration>,
}

impl State {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().expect("dhcp")
    }

    pub(crate) fn set_probe_wait(&self, wait: Duration) {
        self.lock().probe_wait = Some(wait);
    }
}

impl Shared {
    fn settings(&mut self, host: &dyn Host) -> Option<DhcpSettings> {
        self.settings
            .get_or_insert_with(|| {
                let document = host.load(SETTINGS_DOCUMENT).ok().flatten()?;
                serde_json::from_str::<SettingsDocument>(&document)
                    .ok()
                    .map(|d| d.settings)
            })
            .clone()
    }

    fn leases(&mut self, host: &dyn Host) -> Vec<Lease> {
        if let Some(engine) = &self.engine {
            return engine.leases().to_vec();
        }
        self.leases
            .get_or_insert_with(|| {
                host.load(LEASES_DOCUMENT)
                    .ok()
                    .flatten()
                    .and_then(|d| serde_json::from_str::<LeasesDocument>(&d).ok())
                    .map(|d| d.leases.into_iter().map(Lease::from).collect())
                    .unwrap_or_default()
            })
            .clone()
    }

    fn state(&mut self, host: &dyn Host, running: bool) -> DhcpState {
        let now = seconds(host);
        let leases = self.leases(host);
        let active = |l: &&Lease| l.bound && l.expires > now;
        let active_leases = leases.iter().filter(active).count() as u32;
        let reservations = self
            .settings(host)
            .map(|s| s.reservations)
            .unwrap_or_default();
        let last_client = self
            .last_client
            .as_ref()
            .and_then(|mac| leases.iter().filter(active).find(|l| &l.mac == mac))
            .or_else(|| leases.iter().filter(active).max_by_key(|l| l.expires))
            .map(|l| lease_info(l, &reservations));
        DhcpState {
            running,
            settings: self.settings(host),
            address: if running { self.address } else { None },
            active_leases,
            foreign_server: if running { None } else { self.foreign },
            last_client,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct SettingsDocument {
    version: u32,
    settings: DhcpSettings,
}

#[derive(Serialize, Deserialize)]
struct LeasesDocument {
    version: u32,
    leases: Vec<SavedLease>,
}

#[derive(Serialize, Deserialize)]
struct SavedLease {
    mac: String,
    address: Ipv4Addr,
    hostname: Option<String>,
    expires: u64,
    bound: bool,
}

impl From<SavedLease> for Lease {
    fn from(saved: SavedLease) -> Lease {
        Lease {
            mac: saved.mac,
            address: saved.address,
            hostname: saved.hostname,
            expires: saved.expires,
            bound: saved.bound,
        }
    }
}

pub(crate) fn state(service: &Service) -> DhcpState {
    let running = service.servers.is_running(ServerName::Dhcp);
    service.dhcp.lock().state(service.host(), running)
}

/// The leases in use now, by address.
pub(crate) fn leases(service: &Service) -> LeasesReply {
    let host = service.host();
    let now = seconds(host);
    let mut shared = service.dhcp.lock();
    let reservations = shared
        .settings(host)
        .map(|s| s.reservations)
        .unwrap_or_default();
    let mut leases: Vec<LeaseInfo> = shared
        .leases(host)
        .iter()
        .filter(|l| l.bound && l.expires > now)
        .map(|l| lease_info(l, &reservations))
        .collect();
    leases.sort_by_key(|l| u32::from(l.address));
    LeasesReply { leases }
}

fn lease_info(lease: &Lease, reservations: &[SavedReservation]) -> LeaseInfo {
    LeaseInfo {
        mac: lease.mac.clone(),
        address: lease.address,
        hostname: lease.hostname.clone(),
        expires_at: lease.expires * 1000,
        reserved: reservations
            .iter()
            .any(|r| r.mac == lease.mac && r.address == lease.address),
    }
}

pub(crate) async fn save_settings(
    service: &Service,
    settings: DhcpSettings,
) -> Result<DhcpState, ErrorReply> {
    let settings = check(settings).map_err(|reason| ErrorReply {
        code: "invalid_settings".into(),
        detail: reason.into(),
    })?;
    let document = serde_json::to_string_pretty(&SettingsDocument {
        version: 1,
        settings: settings.clone(),
    })
    .expect("dhcp settings serialise");
    service
        .host()
        .save(SETTINGS_DOCUMENT, &document)
        .map_err(|error| ErrorReply {
            code: "save_failed".into(),
            detail: error.to_string(),
        })?;
    let previous = {
        let mut shared = service.dhcp.lock();
        let previous = shared.settings(service.host());
        shared.settings = Some(Some(settings.clone()));
        if previous.as_ref().map(|p| &p.adapter_id) != Some(&settings.adapter_id) {
            // What the check found was on another interface.
            shared.foreign = None;
        }
        previous
    };
    tracing::info!(?settings, "DHCP settings saved");

    if service.servers.is_running(ServerName::Dhcp) {
        let same_interface = previous.is_some_and(|p| p.adapter_id == settings.adapter_id);
        let reloaded = same_interface && {
            let mut shared = service.dhcp.lock();
            match (shared.address, shared.engine.take()) {
                (Some(address), Some(engine))
                    if Subnet {
                        address,
                        prefix: settings.prefix,
                    }
                    .contains(settings.pool_start) =>
                {
                    let leases = engine.leases().to_vec();
                    shared.engine = Some(Server::new(config(&settings, address), leases));
                    true
                }
                (_, engine) => {
                    shared.engine = engine;
                    false
                }
            }
        };
        if !reloaded {
            stop(service).await;
            return start(service, true).await;
        }
        tracing::info!("DHCP Server reloaded its settings");
    }
    let now = state(service);
    service.publish(Event::DhcpChanged(now.clone()));
    Ok(now)
}

/// Starts the server; with `check`, only if no Foreign DHCP server answers.
pub(crate) async fn start(service: &Service, check: bool) -> Result<DhcpState, ErrorReply> {
    let settings = service
        .dhcp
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
    if crate::tools::sharing::shares_to(service, &adapter.id).await {
        return Err(ErrorReply {
            code: "paused_for_sharing".into(),
            detail: format!("Internet Sharing uses {}", adapter.name),
        });
    }
    if adapter.dhcp {
        return Err(ErrorReply {
            code: "interface_uses_dhcp".into(),
            detail: format!("{} gets its own address from DHCP", adapter.name),
        });
    }
    let address = adapter
        .addresses
        .iter()
        .map(|a| a.address)
        .find(|&address| {
            Subnet {
                address,
                prefix: settings.prefix,
            }
            .contains(settings.pool_start)
        })
        .ok_or_else(|| ErrorReply {
            code: "pool_outside_interface".into(),
            detail: format!("{} has no address in the pool's subnet", adapter.name),
        })?;

    servers::stop(service, ServerName::Dhcp).await;
    servers::before_opening(
        service,
        ServerName::Dhcp,
        &Opening {
            protocols: vec![RuleProtocol::Udp(SERVER_PORT)],
            interface: Some(adapter.name.clone()),
        },
    )
    .await?;
    if check {
        let ours: Vec<Ipv4Addr> = adapter.addresses.iter().map(|a| a.address).collect();
        let mac = adapter
            .mac
            .as_deref()
            .and_then(probe::parse_mac)
            .unwrap_or(probe::FALLBACK_MAC);
        let wait = service.dhcp.lock().probe_wait.unwrap_or(PROBE_WAIT);
        let foreign = find_foreign_server(service.host(), address, mac, &ours, wait).await;
        service.dhcp.lock().foreign = foreign;
        if let Some(foreign) = foreign {
            tracing::warn!(%foreign, %address, "a Foreign DHCP server answers; not starting");
            park(&mut service.dhcp.lock());
            let now = state(service);
            service.publish(Event::DhcpChanged(now.clone()));
            return Ok(now);
        }
    }
    service.dhcp.lock().foreign = None;
    let socket = service
        .host()
        .bind_udp(SocketAddr::from((address, SERVER_PORT)))
        .map_err(|error| {
            let code = if error.kind() == io::ErrorKind::AddrInUse {
                "port_in_use"
            } else {
                "start_failed"
            };
            tracing::warn!(%error, %address, "could not open the DHCP port");
            ErrorReply {
                code: code.into(),
                detail: error.to_string(),
            }
        })?;
    {
        let host = service.host();
        let mut shared = service.dhcp.lock();
        let leases = shared.leases(host);
        shared.engine = Some(Server::new(config(&settings, address), leases));
        shared.address = Some(address);
    }
    let serving = serve(
        socket,
        service.host_handle(),
        service.events_handle(),
        service.dhcp.clone(),
    );
    if let Err(error) = servers::start(
        service,
        ServerName::Dhcp,
        Opening {
            protocols: vec![RuleProtocol::Udp(SERVER_PORT)],
            interface: Some(adapter.name.clone()),
        },
        serving,
    )
    .await
    {
        park(&mut service.dhcp.lock());
        return Err(error);
    }
    let now = state(service);
    service.publish(Event::DhcpChanged(now.clone()));
    Ok(now)
}

pub(crate) async fn stop(service: &Service) -> DhcpState {
    servers::stop(service, ServerName::Dhcp).await;
    {
        let mut shared = service.dhcp.lock();
        park(&mut shared);
        shared.foreign = None;
    }
    let now = state(service);
    service.publish(Event::DhcpChanged(now.clone()));
    now
}

/// Keeps the leases of a stopped server.
fn park(shared: &mut Shared) {
    if let Some(engine) = shared.engine.take() {
        shared.leases = Some(engine.leases().to_vec());
    }
    shared.address = None;
}

/// Broadcasts a DISCOVER from `address` and returns the first other server
/// that answers within `wait`. If the client port can't be opened, the check
/// is skipped (logged): the PC's own DHCP client may hold it.
async fn find_foreign_server(
    host: &dyn Host,
    address: Ipv4Addr,
    mac: [u8; 6],
    ours: &[Ipv4Addr],
    wait: Duration,
) -> Option<Ipv4Addr> {
    let socket = match host.bind_udp(SocketAddr::from((address, CLIENT_PORT))) {
        Ok(socket) => socket,
        Err(error) => {
            tracing::warn!(%error, %address, "could not check for a Foreign DHCP server");
            return None;
        }
    };
    let xid = u32::from_be_bytes([mac[2], mac[3], mac[4], mac[5]]) ^ (seconds(host) as u32);
    let discover = probe::discover(mac, xid).encode();
    let broadcast = SocketAddr::from((Ipv4Addr::BROADCAST, SERVER_PORT));
    if let Err(error) = socket.send_to(&discover, broadcast).await {
        tracing::warn!(%error, %address, "could not send the Foreign DHCP server check");
        return None;
    }
    let listen = async {
        let mut buffer = vec![0u8; 65_536];
        loop {
            let (length, from) = match socket.recv_from(&mut buffer).await {
                Ok(received) => received,
                Err(error) => {
                    tracing::warn!(%error, "the Foreign DHCP server check stopped listening");
                    return None;
                }
            };
            let SocketAddr::V4(from) = from else { continue };
            let Ok(reply) = Packet::parse(&buffer[..length]) else {
                continue;
            };
            if let Some(server) = probe::foreign_server(&reply, xid, *from.ip(), ours) {
                return Some(server);
            }
        }
    };
    tokio::time::timeout(wait, listen).await.ok().flatten()
}

/// Answers clients until the socket fails or the server is stopped.
async fn serve(
    socket: Box<dyn UdpSocket>,
    host: Arc<dyn Host>,
    events: Events,
    state: State,
) -> io::Result<()> {
    let mut buffer = vec![0u8; 65_536];
    loop {
        let (length, _from) = socket.recv_from(&mut buffer).await?;
        let Ok(packet) = Packet::parse(&buffer[..length]) else {
            continue;
        };
        let now = seconds(host.as_ref());
        let (reply, changed) = {
            let mut shared = state.lock();
            let Some(engine) = shared.engine.as_mut() else {
                continue;
            };
            let handled = engine.handle(&packet, now);
            let changed = handled.leases_changed.then(|| engine.leases().to_vec());
            if handled.leases_changed
                && handled.reply.as_ref().and_then(|r| r.packet.message_type())
                    == Some(MessageType::Ack)
            {
                shared.last_client = Some(packet.mac());
            }
            (handled.reply, changed)
        };
        if let Some(reply) = reply {
            tracing::debug!(to = %reply.to, kind = ?reply.packet.message_type(), mac = %packet.mac(), address = %reply.packet.yiaddr, "DHCP reply");
            if let Err(error) = socket
                .send_to(&reply.packet.encode(), SocketAddr::V4(reply.to))
                .await
            {
                tracing::warn!(%error, to = %reply.to, "could not send a DHCP reply");
            }
        }
        if let Some(leases) = changed {
            save_leases(host.as_ref(), &leases);
            let now_state = state.lock().state(host.as_ref(), true);
            tracing::info!(mac = %packet.mac(), active = now_state.active_leases, "DHCP leases changed");
            let _ = events.send(Event::DhcpChanged(now_state));
        }
    }
}

fn save_leases(host: &dyn Host, leases: &[Lease]) {
    let document = LeasesDocument {
        version: 1,
        leases: leases
            .iter()
            .map(|l| SavedLease {
                mac: l.mac.clone(),
                address: l.address,
                hostname: l.hostname.clone(),
                expires: l.expires,
                bound: l.bound,
            })
            .collect(),
    };
    let text = serde_json::to_string_pretty(&document).expect("leases serialise");
    if let Err(error) = host.save(LEASES_DOCUMENT, &text) {
        tracing::warn!(%error, "could not save the DHCP leases");
    }
}

fn config(settings: &DhcpSettings, server: Ipv4Addr) -> Config {
    Config {
        server,
        prefix: settings.prefix,
        pool_start: settings.pool_start,
        pool_end: settings.pool_end,
        lease_seconds: settings.lease_seconds,
        router: settings.router,
        dns: settings.dns.clone(),
        domain: settings.domain.clone(),
        wins: settings.wins,
        extra_options: settings
            .options
            .iter()
            .filter_map(|o| Some((o.code, options::encode(kind(o.kind), &o.value).ok()?)))
            .collect(),
        authoritative: settings.authoritative,
        reservations: settings
            .reservations
            .iter()
            .map(|r| Reservation {
                mac: r.mac.clone(),
                address: r.address,
            })
            .collect(),
        reserved_only: settings.reserved_only,
    }
}

/// The settings cleaned up, or why they can't work.
fn check(settings: DhcpSettings) -> Result<DhcpSettings, &'static str> {
    if !(1..=30).contains(&settings.prefix) {
        return Err("the subnet mask must leave room for clients");
    }
    let pool = Subnet {
        address: settings.pool_start,
        prefix: settings.prefix,
    };
    if !pool.contains(settings.pool_end) {
        return Err("the pool start and end are in different subnets");
    }
    if u32::from(settings.pool_start) > u32::from(settings.pool_end) {
        return Err("the pool ends before it starts");
    }
    for end in [settings.pool_start, settings.pool_end] {
        if end == pool.network() || end == pool.broadcast() || !subnet::is_host_address(end) {
            return Err("the pool holds an address clients can't use");
        }
    }
    if settings.lease_seconds < 60 {
        return Err("leases last at least a minute");
    }
    let usable = |a: &Ipv4Addr| subnet::is_host_address(*a);
    if !settings.router.iter().all(usable)
        || !settings.dns.iter().all(usable)
        || !settings.wins.iter().all(usable)
    {
        return Err("a router, DNS or WINS address is not usable");
    }
    let domain = settings
        .domain
        .map(|d| d.trim().to_string())
        .filter(|d| !d.is_empty());
    if domain.as_ref().is_some_and(|d| d.len() > 255) {
        return Err("the domain name is too long");
    }
    for (index, added) in settings.options.iter().enumerate() {
        if options::is_reserved(added.code) {
            return Err("that option comes from the Settings tab or the server");
        }
        if settings.options[..index]
            .iter()
            .any(|o| o.code == added.code)
        {
            return Err("an option is added twice");
        }
        if options::kind_of(added.code).is_some_and(|k| k != kind(added.kind)) {
            return Err("that option's value is of another kind");
        }
        options::encode(kind(added.kind), &added.value).map_err(|bad| bad.0)?;
    }
    let mut reservations = Vec::with_capacity(settings.reservations.len());
    for reservation in &settings.reservations {
        let mac = probe::parse_mac(&reservation.mac).ok_or("a reservation's MAC is not valid")?;
        let mac = mac.map(|b| format!("{b:02X}")).join("-");
        let address = reservation.address;
        if !pool.contains(address)
            || address == pool.network()
            || address == pool.broadcast()
            || !subnet::is_host_address(address)
        {
            return Err("a reserved address is not in the pool's subnet");
        }
        if reservations
            .iter()
            .any(|r: &SavedReservation| r.mac == mac || r.address == address)
        {
            return Err("a device or address is reserved twice");
        }
        let name = reservation
            .name
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(|n| n.chars().take(64).collect());
        reservations.push(SavedReservation { mac, address, name });
    }
    Ok(DhcpSettings {
        domain,
        reservations,
        ..settings
    })
}

fn kind(kind: OptionKind) -> Kind {
    match kind {
        OptionKind::Addresses => Kind::Addresses,
        OptionKind::Text => Kind::Text,
        OptionKind::Domains => Kind::Domains,
        OptionKind::Routes => Kind::Routes,
        OptionKind::Hex => Kind::Hex,
    }
}

fn seconds(host: &dyn Host) -> u64 {
    host.now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}
