//! The servers the service runs (Syslog, DHCP, File Server, iperf3, Neighbor
//! Discovery, Packet Capture): starting and stopping them, and the inbound firewall rule each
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
use matools_host::firewall::{InboundRule, NetworkProfiles, RuleProgram, RuleProtocol};
use matools_protocol::service::{Server, ServerChange};
use matools_protocol::{ErrorReply, Event};
use tokio::sync::broadcast;

use crate::Service;

const ALL_SERVERS: [Server; 6] = [
    Server::Dhcp,
    Server::Tftp,
    Server::Syslog,
    Server::Neighbors,
    Server::Iperf,
    Server::Capture,
];

/// The name of the firewall rule a server has while it runs.
pub(crate) fn rule_name(server: Server) -> &'static str {
    match server {
        Server::Dhcp => "MaTools – DHCP Server",
        Server::Tftp => "MaTools – File Server",
        Server::Syslog => "MaTools – Syslog",
        Server::Neighbors => "MaTools – Neighbor Discovery",
        Server::Iperf => "MaTools – iperf3",
        // Never used: it lets nothing in.
        Server::Capture => "MaTools – Packet Capture",
    }
}

fn description(server: Server) -> &'static str {
    match server {
        Server::Dhcp => "Lets devices reach the MaTools DHCP Server while it runs.",
        Server::Tftp => "Lets devices reach the MaTools File Server while it runs.",
        Server::Syslog => "Lets devices send syslog messages to MaTools while it receives them.",
        Server::Neighbors => "Lets MaTools hear neighbor announcements while it listens.",
        Server::Iperf => "Lets other machines run Speed Test against this PC while it serves.",
        Server::Capture => "",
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

/// The rules a server gets for `opening`. Where Windows asks before each
/// change, they stay when the server stops, so they are for its program
/// only: with the server stopped, they let nothing in.
fn rules(host: &dyn Host, server: Server, opening: &Opening) -> Vec<InboundRule> {
    let program = host.asks_permission().then_some(match server {
        Server::Iperf => RuleProgram::Iperf3,
        _ => RuleProgram::MaTools,
    });
    opening
        .protocols
        .iter()
        .map(|&protocol| InboundRule {
            name: rule_name(server).into(),
            description: description(server).into(),
            protocol,
            profiles: NetworkProfiles::ALL,
            interface: opening.interface.clone(),
            program,
        })
        .collect()
}

/// Makes sure the server's firewall rules are there. Where Windows asks
/// before each change, it asks only if they aren't yet.
async fn let_in(service: &Service, server: Server, opening: &Opening) -> Result<(), ErrorReply> {
    if server == Server::Capture {
        return Ok(()); // It only watches.
    }
    let host = service.host_handle();
    let rules = rules(host.as_ref(), server, opening);
    blocking(host, move |host| {
        if host.asks_permission() && (rules.is_empty() || host.has_firewall_rules(&rules)?) {
            return Ok(());
        }
        // A rule left behind by a run that ended badly would double up.
        host.replace_firewall_rules(&[rule_name(server).to_owned()], &rules)
    })
    .await
    .map_err(|error| {
        tracing::warn!(%error, ?server, "could not add the server's firewall rule");
        ErrorReply {
            code: "firewall_failed".into(),
            detail: error.to_string(),
        }
    })
}

/// To call before a server opens its port. Without the service, Windows
/// would show its own firewall question the moment a port opens that no
/// rule covers; with it, [`start`] adds the rule and this does nothing.
pub(crate) async fn before_opening(
    service: &Service,
    server: Server,
    opening: &Opening,
) -> Result<(), ErrorReply> {
    if service.host().asks_permission() {
        let_in(service, server, opening).await?;
    }
    Ok(())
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
    let_in(service, server, &opening).await?;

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
    if host.asks_permission() {
        return; // They stay, see `rules`.
    }
    let names = match host.firewall_rule_names() {
        Ok(names) => names,
        Err(error) => {
            tracing::warn!(%error, "could not read the firewall rules");
            return;
        }
    };
    for name in idle_rule_names(service) {
        if !names.iter().any(|n| n == name) {
            continue;
        }
        match host.remove_firewall_rules_named(name) {
            Ok(()) => tracing::info!(rule = name, "removed a leftover server rule"),
            Err(error) => tracing::warn!(%error, rule = name, "could not remove a leftover rule"),
        }
    }
}

/// The names of the rules servers that aren't running would have. Where
/// Windows asks before each change those rules stay, see `rules`.
pub(crate) fn idle_rule_names(service: &Service) -> Vec<&'static str> {
    ALL_SERVERS
        .into_iter()
        .filter(|&server| !service.servers.is_running(server))
        .map(rule_name)
        .chain(OLD_RULE_NAMES)
        .collect()
}

async fn remove_rule(host: Arc<dyn Host>, server: Server) {
    if host.asks_permission() || server == Server::Capture {
        return; // It stays, see `rules`; a capture has none.
    }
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
