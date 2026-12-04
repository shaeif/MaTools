//! Traceroute: echoes with a growing hop limit; each router on the way
//! answers "time exceeded" until the target itself replies. One echo per
//! hop; a hop that doesn't answer in time is listed as silent. Names come
//! from reverse DNS as they arrive. One trace runs at a time.

use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use matools_host::Host;
use matools_host::probes::{Echo, EchoOptions};
use matools_protocol::ping::{DEFAULT_MAX_HOPS, Hop, MAX_HOPS, TraceRequest, TraceState};
use matools_protocol::{ErrorReply, Event};
use tokio::task::{JoinHandle, JoinSet};

use crate::Service;
use crate::servers::Events;

/// How long each hop has to answer.
const HOP_TIMEOUT: Duration = Duration::from_secs(2);
/// How long a hop's name may take.
const NAME_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub(crate) struct State {
    shared: Arc<Mutex<Shared>>,
}

impl Default for State {
    fn default() -> Self {
        State {
            shared: Arc::new(Mutex::new(Shared {
                trace: TraceState {
                    running: false,
                    target: None,
                    address: None,
                    max_hops: DEFAULT_MAX_HOPS,
                    hops: Vec::new(),
                    reached: false,
                },
                generation: 0,
                task: None,
            })),
        }
    }
}

struct Shared {
    trace: TraceState,
    /// Counts traces; a task only records while its trace is the latest.
    generation: u64,
    task: Option<JoinHandle<()>>,
}

impl State {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().expect("trace")
    }
}

pub(crate) fn state(service: &Service) -> TraceState {
    service.trace.lock().trace.clone()
}

pub(crate) async fn start(
    service: &Service,
    request: TraceRequest,
) -> Result<TraceState, ErrorReply> {
    let target = request.target.trim().to_string();
    if target.is_empty() || target.contains(char::is_whitespace) {
        return Err(ErrorReply {
            code: "invalid_target".into(),
            detail: format!("{target:?} is not an address or host name"),
        });
    }
    if !(1..=MAX_HOPS).contains(&request.max_hops) {
        return Err(ErrorReply {
            code: "invalid_max_hops".into(),
            detail: format!("{} is not 1 to {MAX_HOPS}", request.max_hops),
        });
    }
    let address = super::pings::address_of(service.host(), &target).await?;
    end_running(service).await;
    let (now, generation) = {
        let mut shared = service.trace.lock();
        shared.generation += 1;
        shared.trace = TraceState {
            running: true,
            target: Some(target.clone()),
            address: Some(address),
            max_hops: request.max_hops,
            hops: Vec::new(),
            reached: false,
        };
        (shared.trace.clone(), shared.generation)
    };
    tracing::info!(%target, %address, "tracing");
    let task = tokio::spawn(trace(
        Trace {
            host: service.host_handle(),
            state: service.trace.clone(),
            events: service.events_handle(),
            generation,
        },
        address,
        request.max_hops,
    ));
    {
        let mut shared = service.trace.lock();
        if shared.generation == generation && shared.trace.running {
            shared.task = Some(task);
        }
    }
    service.publish(Event::TraceChanged(now.clone()));
    Ok(now)
}

pub(crate) async fn stop(service: &Service) -> TraceState {
    end_running(service).await;
    let now = state(service);
    service.publish(Event::TraceChanged(now.clone()));
    now
}

async fn end_running(service: &Service) {
    let task = {
        let mut shared = service.trace.lock();
        shared.generation += 1;
        shared.trace.running = false;
        shared.task.take()
    };
    if let Some(task) = task {
        task.abort();
        let _ = task.await;
    }
}

struct Trace {
    host: Arc<dyn Host>,
    state: State,
    events: Events,
    generation: u64,
}

impl Trace {
    /// Changes the trace if it is still the latest, and publishes it.
    fn update(&self, change: impl FnOnce(&mut TraceState)) -> bool {
        let now = {
            let mut shared = self.state.lock();
            if shared.generation != self.generation {
                return false;
            }
            change(&mut shared.trace);
            shared.trace.clone()
        };
        let _ = self.events.send(Event::TraceChanged(now));
        true
    }
}

async fn trace(trace: Trace, address: IpAddr, max_hops: u8) {
    let mut names = JoinSet::new();
    for ttl in 1..=max_hops {
        let echo = trace
            .host
            .echo(
                address,
                EchoOptions {
                    timeout: HOP_TIMEOUT,
                    ttl: Some(ttl),
                    ..Default::default()
                },
            )
            .await;
        let (from, time, last) = match echo {
            Ok(Echo::Reply { from, time }) => (Some(from), Some(time), true),
            Ok(Echo::TtlExpired { from, time }) => (Some(from), Some(time), false),
            // Nothing lies beyond a router that says the target can't be
            // reached.
            Ok(Echo::Unreachable { from }) => (from, None, true),
            Ok(Echo::NoAnswer) | Err(_) => (None, None, false),
        };
        let reached = last && from == Some(address) && time.is_some();
        let hop = Hop {
            ttl,
            address: from,
            name: None,
            time_ms: time.map(|t| (t.as_secs_f64() * 10_000.0).round() / 10.0),
        };
        if !trace.update(|state| {
            state.hops.push(hop);
            state.reached = reached;
        }) {
            return;
        }
        if let Some(from) = from {
            let host = trace.host.clone();
            names.spawn(async move {
                let name = tokio::time::timeout(NAME_TIMEOUT, host.reverse_dns(from))
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .flatten();
                (ttl, name)
            });
        }
        if last {
            break;
        }
    }
    while let Some(done) = names.join_next().await {
        if let Ok((ttl, Some(name))) = done {
            trace.update(|state| {
                if let Some(hop) = state.hops.iter_mut().find(|h| h.ttl == ttl) {
                    hop.name = Some(name);
                }
            });
        }
    }
    trace.update(|state| state.running = false);
    let mut shared = trace.state.lock();
    if shared.generation == trace.generation {
        shared.task = None;
    }
}
