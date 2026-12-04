//! Port Check: TCP connects or UDP datagrams to each port of a host, up to
//! [`CONCURRENCY`] at once. Open web ports get their page title. Results
//! stream in as ports answer; one check runs at a time.

use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use matools_host::Host;
use matools_host::listeners::Protocol;
use matools_host::probes::{Connect, UdpAnswer};
use matools_netlogic::{html, ports};
use matools_protocol::ports::{
    ListeningPort, ListeningReply, MAX_PORTS, PortCheckRequest, PortCheckState, PortResult,
    PortStatus, TIMEOUT_MS, Transport,
};
use matools_protocol::{ErrorReply, Event};
use tokio::task::{JoinHandle, JoinSet};

use crate::Service;
use crate::servers::Events;

/// Ports checked at once.
const CONCURRENCY: usize = 64;

#[derive(Clone)]
pub(crate) struct State {
    shared: Arc<Mutex<Shared>>,
}

impl Default for State {
    fn default() -> Self {
        State {
            shared: Arc::new(Mutex::new(Shared {
                check: PortCheckState {
                    running: false,
                    host: None,
                    address: None,
                    protocol: Transport::Tcp,
                    ports: Vec::new(),
                    results: Vec::new(),
                },
                generation: 0,
                task: None,
            })),
        }
    }
}

struct Shared {
    check: PortCheckState,
    /// Counts checks; a task only records while its check is the latest.
    generation: u64,
    task: Option<JoinHandle<()>>,
}

impl State {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().expect("ports")
    }
}

pub(crate) fn state(service: &Service) -> PortCheckState {
    service.ports.lock().check.clone()
}

pub(crate) async fn check(
    service: &Service,
    request: PortCheckRequest,
) -> Result<PortCheckState, ErrorReply> {
    let host = request.host.trim().to_string();
    if host.is_empty() || host.contains(char::is_whitespace) {
        return Err(error(
            "invalid_target",
            format!("{host:?} is not an address or host name"),
        ));
    }
    let mut wanted = Vec::with_capacity(request.ports.len());
    for port in request.ports {
        if !wanted.contains(&port) {
            wanted.push(port);
        }
    }
    if wanted.is_empty() || wanted.contains(&0) || wanted.len() > MAX_PORTS {
        return Err(error(
            "invalid_ports",
            format!("check 1 to {MAX_PORTS} ports from 1 to 65535"),
        ));
    }
    let address = super::pings::address_of(service.host(), &host).await?;
    end_running(service).await;
    let (now, generation) = {
        let mut shared = service.ports.lock();
        shared.generation += 1;
        shared.check = PortCheckState {
            running: true,
            host: Some(host.clone()),
            address: Some(address),
            protocol: request.protocol,
            ports: wanted.clone(),
            results: Vec::new(),
        };
        (shared.check.clone(), shared.generation)
    };
    tracing::info!(%host, %address, ports = wanted.len(), "checking ports");
    let task = tokio::spawn(run(
        Check {
            host: service.host_handle(),
            state: service.ports.clone(),
            events: service.events_handle(),
            generation,
        },
        address,
        wanted,
        request.protocol,
    ));
    {
        let mut shared = service.ports.lock();
        if shared.generation == generation && shared.check.running {
            shared.task = Some(task);
        }
    }
    service.publish(Event::PortsChanged(now.clone()));
    Ok(now)
}

pub(crate) async fn stop(service: &Service) -> PortCheckState {
    end_running(service).await;
    let now = state(service);
    service.publish(Event::PortsChanged(now.clone()));
    now
}

async fn end_running(service: &Service) {
    let task = {
        let mut shared = service.ports.lock();
        shared.generation += 1;
        shared.check.running = false;
        shared.task.take()
    };
    if let Some(task) = task {
        task.abort();
        let _ = task.await;
    }
}

struct Check {
    host: Arc<dyn Host>,
    state: State,
    events: Events,
    generation: u64,
}

impl Check {
    /// Changes the check if it is still the latest, and publishes it.
    fn update(&self, change: impl FnOnce(&mut PortCheckState)) -> bool {
        let now = {
            let mut shared = self.state.lock();
            if shared.generation != self.generation {
                return false;
            }
            change(&mut shared.check);
            shared.check.clone()
        };
        let _ = self.events.send(Event::PortsChanged(now));
        true
    }
}

async fn run(check: Check, address: IpAddr, wanted: Vec<u16>, protocol: Transport) {
    let mut probes = JoinSet::new();
    let mut next = wanted.iter().copied();
    loop {
        while probes.len() < CONCURRENCY
            && let Some(port) = next.next()
        {
            let host = check.host.clone();
            probes.spawn(probe(host, SocketAddr::new(address, port), protocol));
        }
        let Some(done) = probes.join_next().await else {
            break;
        };
        let Ok(result) = done else { continue };
        let recorded = check.update(|state| {
            let at = |port: u16| wanted.iter().position(|p| *p == port);
            let place = state
                .results
                .iter()
                .position(|r| at(r.port) > at(result.port))
                .unwrap_or(state.results.len());
            state.results.insert(place, result);
        });
        if !recorded {
            return;
        }
    }
    check.update(|state| state.running = false);
    let mut shared = check.state.lock();
    if shared.generation == check.generation {
        shared.task = None;
    }
}

async fn probe(host: Arc<dyn Host>, to: SocketAddr, protocol: Transport) -> PortResult {
    let timeout = Duration::from_millis(u64::from(TIMEOUT_MS));
    let port = to.port();
    let (status, time) = match protocol {
        Transport::Tcp => match host.connect_tcp(to, timeout).await {
            Ok(Connect::Open { time }) => (PortStatus::Open, Some(time)),
            Ok(Connect::Refused) => (PortStatus::Closed, None),
            Ok(Connect::NoAnswer) | Err(_) => (PortStatus::Filtered, None),
        },
        Transport::Udp => {
            let started = tokio::time::Instant::now();
            match host.probe_udp(to, &ports::udp_probe(port), timeout).await {
                Ok(UdpAnswer::Reply(_)) => (PortStatus::Open, Some(started.elapsed())),
                Ok(UdpAnswer::Unreachable) => (PortStatus::Closed, None),
                Ok(UdpAnswer::NoAnswer) | Err(_) => (PortStatus::Filtered, None),
            }
        }
    };
    let title = match (status, protocol, ports::web_port(port)) {
        (PortStatus::Open, Transport::Tcp, Some(secure)) => host
            .web_page(to, secure, timeout)
            .await
            .ok()
            .and_then(|page| html::title(&page)),
        _ => None,
    };
    PortResult {
        port,
        status,
        service: ports::service_name(port).map(str::to_string),
        title,
        time_ms: time.map(|t| (t.as_secs_f64() * 10_000.0).round() / 10.0),
    }
}

/// The ports this PC listens on, by port.
pub(crate) fn listening(service: &Service) -> Result<ListeningReply, ErrorReply> {
    let found = service.host().listening().map_err(|e| {
        error(
            "unavailable",
            format!("could not read the port tables: {e}"),
        )
    })?;
    let mut ports: Vec<ListeningPort> = found
        .into_iter()
        .map(|l| ListeningPort {
            protocol: match l.protocol {
                Protocol::Tcp => Transport::Tcp,
                Protocol::Udp => Transport::Udp,
            },
            address: l.address,
            port: l.port,
            pid: l.pid,
            program: l.program,
            services: l.services,
        })
        .collect();
    // Several programs can share a port (multicast listeners): sorting by
    // process too puts a program's identical sockets side by side.
    ports.sort_by_key(|p| (p.port, p.protocol == Transport::Udp, p.address, p.pid));
    ports.dedup();
    Ok(ListeningReply { ports })
}

fn error(code: &str, detail: String) -> ErrorReply {
    ErrorReply {
        code: code.into(),
        detail,
    }
}
