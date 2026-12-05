//! The servers the service runs (Syslog, DHCP, File Server, iperf3, Neighbor
//! Discovery): starting and stopping them, and the inbound firewall rule each
//! one has while it runs, limited to the adapter it serves on.
//!
//! A server is a future that runs until it is stopped. It keeps running when
//! every widget is closed; stopping it, or the future failing, removes its
//! rule and tells the apps.

use std::collections::HashMap;
use std::future::Future;
use std::io;
use std::sync::{Arc, Mutex};

use matools_host::Host;
use matools_host::firewall::{InboundRule, NetworkProfiles, RuleProtocol};
use matools_protocol::service::{Server, ServerChange};
use matools_protocol::{ErrorReply, Event};
use tokio::sync::broadcast;

use crate::Service;

const ALL_SERVERS: [Server; 5] = [
    Server::Dhcp,
    Server::Tftp,
    Server::Syslog,
    Server::Neighbors,
    Server::Iperf,
];

/// The name of the firewall rule a server has while it runs.
pub(crate) fn rule_name(server: Server) -> &'static str {
    match server {
        Server::Dhcp => "MaTools – DHCP Server",
        Server::Tftp => "MaTools – File Server",
        Server::Syslog => "MaTools – Syslog",
        Server::Neighbors => "MaTools – Neighbor Discovery",
        Server::Iperf => "MaTools – iperf3",
    }
}

fn description(server: Server) -> &'static str {
    match server {
        Server::Dhcp => "Lets devices reach the MaTools DHCP Server while it runs.",
        Server::Tftp => "Lets devices reach the MaTools File Server while it runs.",
        Server::Syslog => "Lets devices send syslog messages to MaTools while it receives them.",
        Server::Neighbors => "Lets MaTools hear neighbor announcements while it listens.",
        Server::Iperf => "Lets other machines run Speed Test against this PC while it serves.",
    }
}

/// Rules earlier versions named differently, removed as leftovers.
const OLD_RULE_NAMES: [&str; 1] = ["MaTools – TFTP Server"];

/// A server's work: runs until it is stopped or fails.
pub(crate) type Serve = std::pin::Pin<Box<dyn Future<Output = io::Result<()>> + Send>>;

/// What a server lets in through the firewall: protocols and ports, on one
/// network adapter (by its Windows name) or on all of them.
///
/// By adapter rather than by the address served on: devices also send to
/// 255.255.255.255 (a DHCP Discover, an MNDP announcement), and a rule for
/// one address would drop those.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Opening {
    pub protocols: Vec<RuleProtocol>,
    pub interface: Option<String>,
}

/// The servers running now.
#[derive(Clone, Default)]
pub(crate) struct Servers {
    running: Arc<Mutex<HashMap<Server, Running>>>,
}

struct Running {
    /// Tells this run apart from a later one of the same server.
    run: u64,
    task: tokio::task::JoinHandle<()>,
}

impl Servers {
    pub(crate) fn running(&self) -> Vec<Server> {
        let running = self.running.lock().expect("servers");
        ALL_SERVERS
            .into_iter()
            .filter(|server| running.contains_key(server))
            .collect()
    }

    pub(crate) fn is_running(&self, server: Server) -> bool {
        self.running.lock().expect("servers").contains_key(&server)
    }
}

/// Starts `server`: adds its firewall rule for `opening`, then runs `serve`
/// on the runtime. The server must not be running (stop it first).
pub(crate) async fn start(
    service: &Service,
    server: Server,
    opening: Opening,
    serve: impl Future<Output = io::Result<()>> + Send + 'static,
) -> Result<(), ErrorReply> {
    let host = service.host_handle();
    let rules: Vec<InboundRule> = opening
        .protocols
        .iter()
        .map(|&protocol| InboundRule {
            name: rule_name(server).into(),
            description: description(server).into(),
            protocol,
            profiles: NetworkProfiles::ALL,
            interface: opening.interface.clone(),
        })
        .collect();
    blocking(host.clone(), move |host| {
        // A rule left behind by a run that ended badly would double up.
        host.remove_firewall_rules_named(rule_name(server))?;
        rules
            .iter()
            .try_for_each(|rule| host.add_firewall_rule(rule))
    })
    .await
    .map_err(|error| {
        tracing::warn!(%error, ?server, "could not add the server's firewall rule");
        ErrorReply {
            code: "firewall_failed".into(),
            detail: error.to_string(),
        }
    })?;

    let servers = service.servers.clone();
    let events = service.events_handle();
    let run = next_run();
    // Hold the lock across the spawn so the task can't finish and clean up
    // before it is recorded as running.
    let mut running = servers.running.lock().expect("servers");
    let task = tokio::spawn({
        let servers = servers.clone();
        async move {
            let outcome = serve.await;
            match outcome {
                Ok(()) => tracing::info!(?server, "server finished"),
                Err(error) => tracing::warn!(%error, ?server, "server stopped by an error"),
            }
            let ours = {
                let mut running = servers.running.lock().expect("servers");
                let ours = running.get(&server).is_some_and(|r| r.run == run);
                if ours {
                    running.remove(&server);
                }
                ours
            };
            if ours {
                remove_rule(host, server).await;
                let _ = events.send(changed(server, false));
            }
        }
    });
    running.insert(server, Running { run, task });
    drop(running);
    tracing::info!(?server, interface = ?opening.interface, "server started");
    service.publish(changed(server, true));
    Ok(())
}

/// Stops `server` and removes its firewall rule. Stopping a server that
/// isn't running does nothing.
pub(crate) async fn stop(service: &Service, server: Server) {
    let Some(running) = service
        .servers
        .running
        .lock()
        .expect("servers")
        .remove(&server)
    else {
        return;
    };
    running.task.abort();
    // Wait until the task is gone, so its socket is closed and the port can
    // be bound again straight away.
    let _ = running.task.await;
    remove_rule(service.host_handle(), server).await;
    tracing::info!(?server, "server stopped");
    service.publish(changed(server, false));
}

/// Removes the firewall rules of servers that aren't running, e.g. left by
/// a service that was stopped abruptly. Called as the service starts.
pub(crate) fn remove_leftover_rules(service: &Service) {
    let host = service.host();
    let names = match host.firewall_rule_names() {
        Ok(names) => names,
        Err(error) => {
            tracing::warn!(%error, "could not read the firewall rules");
            return;
        }
    };
    let leftovers = ALL_SERVERS
        .into_iter()
        .filter(|&server| !service.servers.is_running(server))
        .map(rule_name)
        .chain(OLD_RULE_NAMES);
    for name in leftovers {
        if !names.iter().any(|n| n == name) {
            continue;
        }
        match host.remove_firewall_rules_named(name) {
            Ok(()) => tracing::info!(rule = name, "removed a leftover server rule"),
            Err(error) => tracing::warn!(%error, rule = name, "could not remove a leftover rule"),
        }
    }
}

async fn remove_rule(host: Arc<dyn Host>, server: Server) {
    let name = rule_name(server);
    if let Err(error) = blocking(host, move |host| host.remove_firewall_rules_named(name)).await {
        tracing::warn!(%error, ?server, "could not remove the server's firewall rule");
    }
}

fn changed(server: Server, running: bool) -> Event {
    Event::ServerChanged(ServerChange { server, running })
}

fn next_run() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static RUNS: AtomicU64 = AtomicU64::new(1);
    RUNS.fetch_add(1, Ordering::Relaxed)
}

/// Runs a host call off the async runtime: firewall calls can be slow.
async fn blocking<T: Send + 'static>(
    host: Arc<dyn Host>,
    call: impl FnOnce(&dyn Host) -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    tokio::task::spawn_blocking(move || call(host.as_ref()))
        .await
        .unwrap_or_else(|error| Err(io::Error::other(error)))
}

/// Sends events from a server's task, which outlives any one request.
pub(crate) type Events = broadcast::Sender<Event>;
