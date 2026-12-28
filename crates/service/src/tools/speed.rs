//! Speed Test: runs the bundled iperf3 as a client and follows its
//! `--json-stream` output, publishing each second. One test runs at a time;
//! starting another, or stopping, ends the running iperf3.
//!
//! It also runs iperf3 as a server (one of the service's servers, with its
//! firewall rule) and lists the tests other PCs ran against it. The port is
//! saved in the `speed_server` document.

use std::collections::VecDeque;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::UNIX_EPOCH;

use matools_host::Host;
use matools_host::firewall::RuleProtocol;
use matools_host::iperf::{IperfProcess, OutputLine};
use matools_netlogic::iperf::{Event as IperfEvent, Started, parse_line};
use matools_protocol::service::Server;
use matools_protocol::speed::{
    DEFAULT_PORT, KEPT_SERVER_TESTS, MAX_SECONDS, MAX_STREAMS, Protocol, ServerStartRequest,
    ServerState, ServerTest, SpeedState, Test, TestRequest, TestStatus,
};
use matools_protocol::{ErrorReply, Event};
use serde::{Deserialize, Serialize};
use tokio::task::JoinHandle;

use crate::Service;
use crate::servers::{self, Events, Opening};

/// How long iperf3 may take to reach the server, in milliseconds.
const CONNECT_TIMEOUT_MS: u32 = 5000;

#[derive(Clone, Default)]
pub(crate) struct State {
    shared: Arc<Mutex<Shared>>,
}

#[derive(Default)]
struct Shared {
    test: Option<Test>,
    /// Counts tests; a task only records while its test is the latest.
    generation: u64,
    task: Option<JoinHandle<()>>,
    server: ServerShared,
}

#[derive(Default)]
struct ServerShared {
    running: bool,
    /// The saved port, once read (`Some(None)`: never saved).
    port: Option<Option<u16>>,
    /// Newest first.
    tests: VecDeque<ServerTest>,
    error: Option<String>,
}

const SETTINGS_DOCUMENT: &str = "speed_server";

#[derive(Serialize, Deserialize)]
struct SettingsDocument {
    version: u32,
    port: u16,
}

impl Shared {
    fn snapshot(&mut self, host: &dyn Host) -> SpeedState {
        let port = *self.server.port.get_or_insert_with(|| {
            let document = host.load(SETTINGS_DOCUMENT).ok().flatten()?;
            serde_json::from_str::<SettingsDocument>(&document)
                .ok()
                .map(|d| d.port)
        });
        SpeedState {
            test: self.test.clone(),
            server: ServerState {
                running: self.server.running,
                port: port.unwrap_or(DEFAULT_PORT),
                tests: self.server.tests.iter().cloned().collect(),
                error: self.server.error.clone(),
            },
        }
    }
}

impl State {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().expect("speed")
    }
}

pub(crate) fn state(service: &Service) -> SpeedState {
    service.speed.lock().snapshot(service.host())
}

pub(crate) async fn run(service: &Service, request: TestRequest) -> Result<SpeedState, ErrorReply> {
    check(&request)?;
    end_running(service, TestStatus::Stopped).await;
    let process = service
        .host()
        .run_iperf(&client_arguments(&request))
        .map_err(|error| ErrorReply {
            code: if error.kind() == io::ErrorKind::NotFound {
                "iperf_missing".into()
            } else {
                "start_failed".into()
            },
            detail: error.to_string(),
        })?;
    let generation = {
        let mut shared = service.speed.lock();
        shared.generation += 1;
        shared.test = Some(Test {
            request: request.clone(),
            status: TestStatus::Connecting,
            per_second: Vec::new(),
            average_bps: None,
            sent_bytes: None,
            retransmits: None,
            lost_percent: None,
            jitter_ms: None,
            error: None,
        });
        shared.generation
    };
    tracing::info!(server = %request.server, port = request.port, "speed test started");
    let follow = Follow {
        state: service.speed.clone(),
        host: service.host_handle(),
        events: service.events_handle(),
        generation,
    };
    let task = tokio::spawn(async move {
        // Owns the whole process: dropping it (when aborted) ends iperf3.
        let mut process = process;
        let mut problem: Option<String> = None;
        while let Some(line) = process.output.recv().await {
            match line {
                OutputLine::Out(text) => match parse_line(&text) {
                    Some(IperfEvent::Started(_)) => {
                        follow.update(|t| t.status = TestStatus::Running);
                    }
                    Some(IperfEvent::Interval(second)) => follow.update(|t| {
                        t.status = TestStatus::Running;
                        t.per_second.push(second.bits_per_second);
                    }),
                    Some(IperfEvent::Ended(summary)) => follow.update(|t| {
                        t.status = TestStatus::Done;
                        t.average_bps = Some(summary.bits_per_second);
                        t.sent_bytes = summary.sent_bytes;
                        t.retransmits = summary.retransmits;
                        t.lost_percent = summary.lost_percent;
                        t.jitter_ms = summary.jitter_ms;
                    }),
                    Some(IperfEvent::Error(message)) => problem = Some(message),
                    None => {}
                },
                OutputLine::Err(text) if !text.trim().is_empty() => {
                    problem.get_or_insert(text.trim().to_string());
                }
                OutputLine::Err(_) => {}
            }
        }
        // iperf3 has exited.
        follow.update(|t| {
            if t.status != TestStatus::Done {
                t.status = TestStatus::Failed;
                t.error = Some(
                    problem
                        .take()
                        .unwrap_or_else(|| "iperf3 ended without a result".into()),
                );
            }
        });
        let mut shared = follow.state.lock();
        if shared.generation == follow.generation {
            shared.task = None;
        }
    });
    {
        let mut shared = service.speed.lock();
        if shared.generation == generation {
            shared.task = Some(task);
        }
    }
    let now = state(service);
    service.publish(Event::SpeedChanged(now.clone()));
    Ok(now)
}

pub(crate) async fn stop(service: &Service) -> SpeedState {
    end_running(service, TestStatus::Stopped).await;
    let now = state(service);
    service.publish(Event::SpeedChanged(now.clone()));
    now
}

/// Ends the running test, if any, marking it `status`.
async fn end_running(service: &Service, status: TestStatus) {
    let task = {
        let mut shared = service.speed.lock();
        shared.generation += 1;
        if let Some(test) = shared
            .test
            .as_mut()
            .filter(|t| matches!(t.status, TestStatus::Connecting | TestStatus::Running))
        {
            test.status = status;
        }
        shared.task.take()
    };
    if let Some(task) = task {
        // Dropping the task's process ends iperf3.
        task.abort();
        let _ = task.await;
    }
}

struct Follow {
    state: State,
    host: Arc<dyn Host>,
    events: Events,
    generation: u64,
}

impl Follow {
    /// Changes the test if it is still the latest, and publishes it.
    fn update(&self, change: impl FnOnce(&mut Test)) {
        let now = {
            let mut shared = self.state.lock();
            if shared.generation != self.generation {
                return;
            }
            let Some(test) = shared.test.as_mut() else {
                return;
            };
            change(test);
            shared.snapshot(self.host.as_ref())
        };
        let _ = self.events.send(Event::SpeedChanged(now));
    }
}

pub(crate) async fn server_start(
    service: &Service,
    request: ServerStartRequest,
) -> Result<SpeedState, ErrorReply> {
    let port = request.port;
    if port == 0 {
        return Err(ErrorReply {
            code: "invalid_port".into(),
            detail: "the port must be 1 to 65535".into(),
        });
    }
    let document =
        serde_json::to_string(&SettingsDocument { version: 1, port }).expect("settings serialise");
    if let Err(error) = service.host().save(SETTINGS_DOCUMENT, &document) {
        tracing::warn!(%error, "could not save the iperf3 server's port");
    }
    servers::stop(service, Server::Iperf).await;
    servers::before_opening(
        service,
        Server::Iperf,
        &Opening {
            protocols: vec![RuleProtocol::Tcp(port), RuleProtocol::Udp(port)],
            interface: None,
        },
    )
    .await?;
    let process = service
        .host()
        .run_iperf(&server_arguments(port))
        .map_err(|error| ErrorReply {
            code: if error.kind() == io::ErrorKind::NotFound {
                "iperf_missing".into()
            } else {
                "start_failed".into()
            },
            detail: error.to_string(),
        })?;
    {
        let mut shared = service.speed.lock();
        shared.server.port = Some(Some(port));
        shared.server.running = true;
        shared.server.error = None;
    }
    let serving = serve(
        process,
        service.speed.clone(),
        service.host_handle(),
        service.events_handle(),
    );
    if let Err(error) = servers::start(
        service,
        Server::Iperf,
        Opening {
            protocols: vec![RuleProtocol::Tcp(port), RuleProtocol::Udp(port)],
            interface: None,
        },
        serving,
    )
    .await
    {
        service.speed.lock().server.running = false;
        return Err(error);
    }
    tracing::info!(port, "iperf3 server started");
    let now = state(service);
    service.publish(Event::SpeedChanged(now.clone()));
    Ok(now)
}

pub(crate) async fn server_stop(service: &Service) -> SpeedState {
    servers::stop(service, Server::Iperf).await;
    service.speed.lock().server.running = false;
    let now = state(service);
    service.publish(Event::SpeedChanged(now.clone()));
    now
}

/// Follows the iperf3 server until it exits, recording each finished test.
async fn serve(
    mut process: IperfProcess,
    state: State,
    host: Arc<dyn Host>,
    events: Events,
) -> io::Result<()> {
    let mut current: Option<Started> = None;
    let mut problem: Option<String> = None;
    while let Some(line) = process.output.recv().await {
        let text = match line {
            OutputLine::Out(text) => text,
            OutputLine::Err(text) => {
                if !text.trim().is_empty() {
                    problem = Some(text.trim().to_string());
                }
                continue;
            }
        };
        match parse_line(&text) {
            Some(IperfEvent::Started(started)) => current = Some(started),
            Some(IperfEvent::Ended(summary)) => {
                let Some(started) = current.take() else {
                    continue;
                };
                let at_ms = started.at.map(|s| s * 1000).unwrap_or_else(|| {
                    host.now()
                        .duration_since(UNIX_EPOCH)
                        .map_or(0, |d| d.as_millis() as u64)
                });
                let test = ServerTest {
                    from: started.remote.unwrap_or_default(),
                    at_ms,
                    protocol: if started.udp {
                        Protocol::Udp
                    } else {
                        Protocol::Tcp
                    },
                    seconds: started.seconds,
                    reverse: started.reverse,
                    bits_per_second: summary.bits_per_second,
                };
                tracing::info!(from = %test.from, "iperf3 test from another PC");
                let now = {
                    let mut shared = state.lock();
                    shared.server.tests.push_front(test);
                    shared.server.tests.truncate(KEPT_SERVER_TESTS);
                    shared.snapshot(host.as_ref())
                };
                let _ = events.send(Event::SpeedChanged(now));
            }
            // A client's test failing doesn't stop the server; remember it
            // in case the server exits next.
            Some(IperfEvent::Error(message)) => {
                current = None;
                problem = Some(message);
            }
            _ => {}
        }
    }
    let reason = problem.unwrap_or_else(|| "iperf3 stopped".into());
    let now = {
        let mut shared = state.lock();
        shared.server.running = false;
        shared.server.error = Some(reason.clone());
        shared.snapshot(host.as_ref())
    };
    let _ = events.send(Event::SpeedChanged(now));
    Err(io::Error::other(reason))
}

fn server_arguments(port: u16) -> Vec<String> {
    vec![
        "-s".into(),
        "-p".into(),
        port.to_string(),
        "--json-stream".into(),
        "--forceflush".into(),
    ]
}

fn check(request: &TestRequest) -> Result<(), ErrorReply> {
    let server = request.server.trim();
    // A leading '-' would be read by iperf3 as an option.
    if server.is_empty() || server.starts_with('-') || server.contains(char::is_whitespace) {
        return Err(ErrorReply {
            code: "invalid_server".into(),
            detail: format!("{server:?} is not an address or host name"),
        });
    }
    if request.port == 0 {
        return Err(ErrorReply {
            code: "invalid_port".into(),
            detail: "the port must be 1 to 65535".into(),
        });
    }
    if !(1..=MAX_SECONDS).contains(&request.seconds) {
        return Err(ErrorReply {
            code: "invalid_seconds".into(),
            detail: format!("a test lasts 1 to {MAX_SECONDS} seconds"),
        });
    }
    if !(1..=MAX_STREAMS).contains(&request.streams) {
        return Err(ErrorReply {
            code: "invalid_streams".into(),
            detail: format!("1 to {MAX_STREAMS} streams"),
        });
    }
    Ok(())
}

/// iperf3's arguments for a test. UDP is sent as fast as it will go
/// (`-b 0`), since the point is to find the limit.
fn client_arguments(request: &TestRequest) -> Vec<String> {
    let mut arguments: Vec<String> = vec![
        "-c".into(),
        request.server.trim().into(),
        "-p".into(),
        request.port.to_string(),
        "-t".into(),
        request.seconds.to_string(),
        "-P".into(),
        request.streams.to_string(),
        "--connect-timeout".into(),
        CONNECT_TIMEOUT_MS.to_string(),
        "--json-stream".into(),
        "--forceflush".into(),
    ];
    if request.protocol == Protocol::Udp {
        arguments.extend(["-u".into(), "-b".into(), "0".into()]);
    }
    if request.reverse {
        arguments.push("-R".into());
    }
    arguments
}
