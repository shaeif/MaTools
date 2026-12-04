//! Seam 1: Speed Test's iperf3 server mode through the service request
//! interface, against the fake host's iperf3 and firewall.

use std::sync::Arc;
use std::time::Duration;

use matools_host::fake::{FakeHost, IperfScript};
use matools_host::firewall::RuleProtocol;
use matools_host::iperf::OutputLine;
use matools_protocol::speed::{Protocol, ServerStartRequest, ServerTest, SpeedState};
use matools_protocol::{ErrorReply, Reply, Request};
use matools_service::Service;

const RULE: &str = "MaTools – iperf3";

fn start_line(from: &str, protocol: &str, seconds: u32, reverse: u8) -> String {
    format!(
        r#"{{"event":"start","data":{{"connected":[{{"remote_host":"{from}","remote_port":50000}}],"timestamp":{{"timesecs":1796374800}},"test_start":{{"protocol":"{protocol}","num_streams":1,"duration":{seconds},"reverse":{reverse}}}}}}}"#
    )
}

fn end_line(bps: f64) -> String {
    format!(
        r#"{{"event":"end","data":{{"sum_sent":{{"bytes":1,"bits_per_second":{bps}}},"sum_received":{{"bytes":1,"bits_per_second":{bps}}}}}}}"#
    )
}

fn out(after_ms: u64, line: String) -> (Duration, OutputLine) {
    (Duration::from_millis(after_ms), OutputLine::Out(line))
}

/// Two other PCs test against the server, which keeps running.
fn serving() -> IperfScript {
    IperfScript {
        lines: vec![
            out(1000, start_line("192.168.50.150", "TCP", 30, 0)),
            out(30_000, end_line(2.31e9)),
            out(5000, start_line("192.168.50.101", "UDP", 10, 1)),
            out(10_000, end_line(936e6)),
        ],
        keep_running: true,
    }
}

async fn speed(service: &Service, request: Request) -> Result<SpeedState, ErrorReply> {
    match service.handle(request).await? {
        Reply::SpeedState(state) => Ok(state),
        other => panic!("expected the speed state, got {other:?}"),
    }
}

fn start(port: u16) -> Request {
    Request::SpeedServerStart(ServerStartRequest { port })
}

#[tokio::test(start_paused = true)]
async fn the_server_starts_with_its_rule_and_stops_without_it() {
    let host = Arc::new(FakeHost::new());
    host.set_iperf(serving());
    let service = Service::new(host.clone());

    let started = speed(&service, start(5201)).await.unwrap();

    assert!(started.server.running);
    assert_eq!(started.server.port, 5201);
    assert_eq!(
        host.iperf_runs()[0].join(" "),
        "-s -p 5201 --json-stream --forceflush"
    );
    let rules = host.recorded_firewall_rule_additions();
    assert_eq!(rules.len(), 2);
    assert!(
        rules
            .iter()
            .all(|r| r.name == RULE && r.local_address.is_none())
    );
    assert_eq!(
        rules.iter().map(|r| r.protocol).collect::<Vec<_>>(),
        [RuleProtocol::Tcp(5201), RuleProtocol::Udp(5201)]
    );

    let stopped = speed(&service, Request::SpeedServerStop).await.unwrap();

    assert!(!stopped.server.running);
    assert_eq!(host.iperf_running(), 0);
    assert!(!host.firewall_rules().contains(&RULE.to_string()));
}

#[tokio::test(start_paused = true)]
async fn tests_from_other_pcs_are_listed_newest_first() {
    let host = Arc::new(FakeHost::new());
    host.set_iperf(serving());
    let service = Service::new(host);
    speed(&service, start(5201)).await.unwrap();

    tokio::time::sleep(Duration::from_secs(60)).await;

    let state = speed(&service, Request::SpeedState).await.unwrap();
    assert!(state.server.running);
    assert_eq!(
        state.server.tests,
        [
            ServerTest {
                from: "192.168.50.101".into(),
                at_ms: 1_796_374_800_000,
                protocol: Protocol::Udp,
                seconds: 10,
                reverse: true,
                bits_per_second: 936e6,
            },
            ServerTest {
                from: "192.168.50.150".into(),
                at_ms: 1_796_374_800_000,
                protocol: Protocol::Tcp,
                seconds: 30,
                reverse: false,
                bits_per_second: 2.31e9,
            },
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn a_server_that_exits_says_why_and_loses_its_rule() {
    let host = Arc::new(FakeHost::new());
    host.set_iperf(IperfScript {
        lines: vec![out(
            100,
            r#"{"event":"error","data":"unable to start listener for connections: Address already in use"}"#
                .into(),
        )],
        keep_running: false,
    });
    let service = Service::new(host.clone());
    speed(&service, start(5201)).await.unwrap();

    tokio::time::sleep(Duration::from_secs(1)).await;

    let state = speed(&service, Request::SpeedState).await.unwrap();
    assert!(!state.server.running);
    assert_eq!(
        state.server.error.as_deref(),
        Some("unable to start listener for connections: Address already in use")
    );
    assert!(!host.firewall_rules().contains(&RULE.to_string()));
}

#[tokio::test(start_paused = true)]
async fn the_port_is_remembered() {
    let host = Arc::new(FakeHost::new());
    host.set_iperf(serving());
    let service = Service::new(host.clone());
    assert_eq!(
        speed(&service, Request::SpeedState)
            .await
            .unwrap()
            .server
            .port,
        5201,
        "iperf3's usual port at first"
    );
    speed(&service, start(5301)).await.unwrap();
    speed(&service, Request::SpeedServerStop).await.unwrap();

    let restarted = Service::new(host);

    assert_eq!(
        speed(&restarted, Request::SpeedState)
            .await
            .unwrap()
            .server
            .port,
        5301
    );
}

#[tokio::test]
async fn the_server_needs_iperf3_and_a_port() {
    let service = Service::new(Arc::new(FakeHost::new()));
    assert_eq!(
        speed(&service, start(5201)).await.unwrap_err().code,
        "iperf_missing"
    );
    assert_eq!(
        speed(&service, start(0)).await.unwrap_err().code,
        "invalid_port"
    );
}
