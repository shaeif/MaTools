//! Speed Test: runs the bundled iperf3 as a client and follows its
//! `--json-stream` output, publishing each second. One test runs at a time;
//! starting another, or stopping, ends the running iperf3.

use std::io;
use std::sync::{Arc, Mutex, MutexGuard};

use matools_host::iperf::OutputLine;
use matools_netlogic::iperf::{Event as IperfEvent, parse_line};
use matools_protocol::speed::{
    MAX_SECONDS, MAX_STREAMS, Protocol, SpeedState, Test, TestRequest, TestStatus,
};
use matools_protocol::{ErrorReply, Event};
use tokio::task::JoinHandle;

use crate::Service;
use crate::servers::Events;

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
}

impl State {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().expect("speed")
    }
}

pub(crate) fn state(service: &Service) -> SpeedState {
    SpeedState {
        test: service.speed.lock().test.clone(),
    }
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
            SpeedState {
                test: shared.test.clone(),
            }
        };
        let _ = self.events.send(Event::SpeedChanged(now));
    }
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
