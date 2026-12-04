//! Ping: several targets pinged continuously at one interval, each in its
//! own task, keeping the counts, average and the latest replies for the
//! graph. Every open Ping widget (large or small) follows the same targets.
//! Targets last while the service runs; Stop all pauses them.

use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, UNIX_EPOCH};

use matools_host::Host;
use matools_host::probes::{Echo, EchoOptions};
use matools_protocol::ping::{
    AddTarget, DEFAULT_INTERVAL_MS, HISTORY, MAX_INTERVAL_MS, MIN_INTERVAL_MS, PingState,
    PingTarget,
};
use matools_protocol::{ErrorReply, Event};
use tokio::task::JoinHandle;

use crate::Service;
use crate::servers::Events;

#[derive(Clone)]
pub(crate) struct State {
    shared: Arc<Mutex<Shared>>,
}

impl Default for State {
    fn default() -> Self {
        State {
            shared: Arc::new(Mutex::new(Shared {
                running: true,
                interval_ms: DEFAULT_INTERVAL_MS,
                targets: Vec::new(),
                last_id: 0,
            })),
        }
    }
}

struct Shared {
    running: bool,
    interval_ms: u32,
    targets: Vec<Target>,
    last_id: u64,
}

struct Target {
    info: PingTarget,
    /// The sum of every reply's time, for the average.
    total_ms: f64,
    /// Pings it while running.
    task: Option<JoinHandle<()>>,
}

impl State {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().expect("ping")
    }
}

impl Shared {
    fn state(&self) -> PingState {
        PingState {
            running: self.running,
            interval_ms: self.interval_ms,
            targets: self.targets.iter().map(|t| t.info.clone()).collect(),
        }
    }
}

pub(crate) fn state(service: &Service) -> PingState {
    service.pings.lock().state()
}

pub(crate) async fn add(service: &Service, request: AddTarget) -> Result<PingState, ErrorReply> {
    let target = request.target.trim().to_string();
    if target.is_empty() || target.contains(char::is_whitespace) {
        return Err(ErrorReply {
            code: "invalid_target".into(),
            detail: format!("{target:?} is not an address or host name"),
        });
    }
    let address = address_of(service.host(), &target).await?;
    let started_at = service
        .host()
        .now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let now = {
        let mut shared = service.pings.lock();
        shared.last_id += 1;
        let id = shared.last_id;
        let task = shared.running.then(|| spawn(service, id, address));
        shared.targets.push(Target {
            info: PingTarget {
                id,
                target: target.clone(),
                address,
                sent: 0,
                received: 0,
                last_ms: None,
                average_ms: None,
                history: Vec::new(),
                started_at,
            },
            total_ms: 0.0,
            task,
        });
        shared.state()
    };
    tracing::info!(%target, %address, "pinging");
    service.publish(Event::PingChanged(now.clone()));
    Ok(now)
}

/// The address to ping: `target` itself, or what it resolves to (IPv4
/// first).
pub(crate) async fn address_of(host: &dyn Host, target: &str) -> Result<IpAddr, ErrorReply> {
    if let Ok(address) = target.parse() {
        return Ok(address);
    }
    let found = host.resolve(target).await.map_err(|error| ErrorReply {
        code: "unknown_host".into(),
        detail: format!("{target}: {error}"),
    })?;
    found
        .iter()
        .find(|a| a.is_ipv4())
        .or(found.first())
        .copied()
        .ok_or_else(|| ErrorReply {
            code: "unknown_host".into(),
            detail: format!("{target} has no address"),
        })
}

pub(crate) fn remove(service: &Service, id: u64) -> PingState {
    let now = {
        let mut shared = service.pings.lock();
        if let Some(at) = shared.targets.iter().position(|t| t.info.id == id)
            && let Some(task) = shared.targets.remove(at).task
        {
            task.abort();
        }
        shared.state()
    };
    service.publish(Event::PingChanged(now.clone()));
    now
}

pub(crate) fn set_interval(service: &Service, interval_ms: u32) -> Result<PingState, ErrorReply> {
    if !(MIN_INTERVAL_MS..=MAX_INTERVAL_MS).contains(&interval_ms) {
        return Err(ErrorReply {
            code: "invalid_interval".into(),
            detail: format!("{interval_ms} ms is not {MIN_INTERVAL_MS} to {MAX_INTERVAL_MS}"),
        });
    }
    let now = {
        let mut shared = service.pings.lock();
        shared.interval_ms = interval_ms;
        shared.state()
    };
    service.publish(Event::PingChanged(now.clone()));
    Ok(now)
}

pub(crate) fn set_running(service: &Service, running: bool) -> PingState {
    let now = {
        let mut shared = service.pings.lock();
        shared.running = running;
        let mut targets = std::mem::take(&mut shared.targets);
        for target in &mut targets {
            match (running, target.task.take()) {
                (true, None) => {
                    target.task = Some(spawn(service, target.info.id, target.info.address))
                }
                (true, Some(task)) => target.task = Some(task),
                (false, Some(task)) => task.abort(),
                (false, None) => {}
            }
        }
        shared.targets = targets;
        shared.state()
    };
    service.publish(Event::PingChanged(now.clone()));
    now
}

fn spawn(service: &Service, id: u64, address: IpAddr) -> JoinHandle<()> {
    tokio::spawn(ping(
        service.host_handle(),
        service.pings.clone(),
        service.events_handle(),
        id,
        address,
    ))
}

/// Pings one target until its task is aborted.
async fn ping(host: Arc<dyn Host>, state: State, events: Events, id: u64, address: IpAddr) {
    loop {
        let interval = Duration::from_millis(u64::from(state.lock().interval_ms));
        let started = tokio::time::Instant::now();
        let echo = host
            .echo(
                address,
                EchoOptions {
                    timeout: interval.clamp(Duration::from_millis(500), Duration::from_secs(2)),
                    ..Default::default()
                },
            )
            .await;
        let time = match echo {
            Ok(Echo::Reply { time, .. }) => Some((time.as_secs_f64() * 10_000.0).round() / 10.0),
            _ => None,
        };
        let updated = {
            let mut shared = state.lock();
            let Some(target) = shared.targets.iter_mut().find(|t| t.info.id == id) else {
                return;
            };
            let info = &mut target.info;
            info.sent += 1;
            info.last_ms = time;
            if let Some(ms) = time {
                info.received += 1;
                target.total_ms += ms;
                info.average_ms =
                    Some((target.total_ms / info.received as f64 * 10.0).round() / 10.0);
            }
            info.history.push(time);
            if info.history.len() > HISTORY {
                info.history.remove(0);
            }
            info.clone()
        };
        let _ = events.send(Event::PingResult(updated));
        tokio::time::sleep_until(started + interval).await;
    }
}
