//! Seam 1: Speed Test (iperf3 client) through the service request
//! interface, against the fake host's iperf3.

use std::sync::Arc;
use std::time::Duration;

use matools_host::fake::{FakeHost, IperfScript};
use matools_host::iperf::OutputLine;
use matools_protocol::speed::{Protocol, SpeedState, Test, TestRequest, TestStatus};
use matools_protocol::{ErrorReply, Event, Reply, Request};
use matools_service::Service;

const START: &str = r#"{"event":"start","data":{"connected":[{"remote_host":"192.168.50.104","remote_port":5201}],"timestamp":{"timesecs":1796374800},"test_start":{"protocol":"TCP","num_streams":4,"duration":3,"reverse":0}}}"#;
const END: &str = r#"{"event":"end","data":{"sum_sent":{"bytes":352800000,"bits_per_second":941000000.0,"retransmits":12},"sum_received":{"bytes":352000000,"bits_per_second":939000000.0}}}"#;

fn second(end: f64, bps: f64) -> String {
    format!(
        r#"{{"event":"interval","data":{{"streams":[],"sum":{{"start":{},"end":{end},"bits_per_second":{bps},"retransmits":4}}}}}}"#,
        end - 1.0
    )
}

fn out(after_ms: u64, line: &str) -> (Duration, OutputLine) {
    (
        Duration::from_millis(after_ms),
        OutputLine::Out(line.into()),
    )
}

fn a_good_test() -> IperfScript {
    IperfScript {
        lines: vec![
            out(50, START),
            out(1000, &second(1.0, 912e6)),
            out(1000, &second(2.0, 938e6)),
            out(1000, &second(3.0, 941e6)),
            out(10, END),
        ],
        keep_running: false,
    }
}

fn request() -> TestRequest {
    TestRequest {
        server: "192.168.50.104".into(),
        port: 5201,
        protocol: Protocol::Tcp,
        seconds: 3,
        streams: 4,
        reverse: false,
    }
}

async fn speed(service: &Service, request: Request) -> Result<SpeedState, ErrorReply> {
    match service.handle(request).await? {
        Reply::SpeedState(state) => Ok(state),
        other => panic!("expected the speed state, got {other:?}"),
    }
}

/// Waits for the test to leave Connecting/Running.
async fn finished(service: &Service) -> Test {
    let mut events = service.subscribe();
    loop {
        if let Some(test) = speed(service, Request::SpeedState).await.unwrap().test
            && !matches!(test.status, TestStatus::Connecting | TestStatus::Running)
        {
            return test;
        }
        if let Event::SpeedChanged(SpeedState {
            test: Some(test), ..
        }) = events.recv().await.unwrap()
            && !matches!(test.status, TestStatus::Connecting | TestStatus::Running)
        {
            return test;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn the_test_settings_become_iperf3_arguments() {
    let host = Arc::new(FakeHost::new());
    host.set_iperf(a_good_test());
    let service = Service::new(host.clone());

    speed(
        &service,
        Request::SpeedRun(TestRequest {
            protocol: Protocol::Udp,
            seconds: 30,
            streams: 8,
            reverse: true,
            port: 5202,
            ..request()
        }),
    )
    .await
    .unwrap();

    assert_eq!(
        host.iperf_runs()[0].join(" "),
        "-c 192.168.50.104 -p 5202 -t 30 -P 8 --connect-timeout 5000 --json-stream --forceflush -u -b 0 -R"
    );
}

#[tokio::test(start_paused = true)]
async fn each_second_is_published_and_the_result_is_kept() {
    let host = Arc::new(FakeHost::new());
    host.set_iperf(a_good_test());
    let service = Service::new(host.clone());
    let mut events = service.subscribe();

    let started = speed(&service, Request::SpeedRun(request())).await.unwrap();
    let test = finished(&service).await;

    assert_eq!(started.test.unwrap().status, TestStatus::Connecting);
    assert_eq!(test.status, TestStatus::Done);
    assert_eq!(test.per_second, [912e6, 938e6, 941e6]);
    assert_eq!(test.average_bps, Some(939e6));
    assert_eq!(test.sent_bytes, Some(352_800_000));
    assert_eq!(test.retransmits, Some(12));
    let mut seconds_seen = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let Event::SpeedChanged(SpeedState { test: Some(t), .. }) = event {
            seconds_seen.push(t.per_second.len());
        }
    }
    seconds_seen.dedup();
    assert_eq!(seconds_seen, [0, 1, 2, 3], "live, a second at a time");
    assert_eq!(host.iperf_running(), 0);
}

#[tokio::test(start_paused = true)]
async fn an_unreachable_server_fails_with_iperf3s_words() {
    let host = Arc::new(FakeHost::new());
    host.set_iperf(IperfScript {
        lines: vec![out(
            5000,
            r#"{"event":"error","data":"unable to connect to server - server may not be running: Connection timed out"}"#,
        )],
        keep_running: false,
    });
    let service = Service::new(host);

    speed(&service, Request::SpeedRun(request())).await.unwrap();
    let test = finished(&service).await;

    assert_eq!(test.status, TestStatus::Failed);
    assert_eq!(
        test.error.as_deref(),
        Some("unable to connect to server - server may not be running: Connection timed out")
    );
}

#[tokio::test(start_paused = true)]
async fn an_iperf3_that_says_nothing_useful_still_fails_cleanly() {
    let host = Arc::new(FakeHost::new());
    host.set_iperf(IperfScript {
        lines: vec![(
            Duration::from_millis(10),
            OutputLine::Err("iperf3: unrecognized option '--json-stream'".into()),
        )],
        keep_running: false,
    });
    let service = Service::new(host);

    speed(&service, Request::SpeedRun(request())).await.unwrap();
    let test = finished(&service).await;

    assert_eq!(test.status, TestStatus::Failed);
    assert_eq!(
        test.error.as_deref(),
        Some("iperf3: unrecognized option '--json-stream'")
    );
}

#[tokio::test(start_paused = true)]
async fn stopping_ends_iperf3_and_keeps_the_seconds_so_far() {
    let host = Arc::new(FakeHost::new());
    host.set_iperf(a_good_test());
    let service = Service::new(host.clone());
    speed(&service, Request::SpeedRun(request())).await.unwrap();
    tokio::time::sleep(Duration::from_millis(1500)).await;

    let stopped = speed(&service, Request::SpeedStop)
        .await
        .unwrap()
        .test
        .unwrap();

    assert_eq!(stopped.status, TestStatus::Stopped);
    assert_eq!(stopped.per_second, [912e6]);
    assert_eq!(host.iperf_running(), 0);
    tokio::time::sleep(Duration::from_secs(10)).await;
    assert_eq!(
        speed(&service, Request::SpeedState)
            .await
            .unwrap()
            .test
            .unwrap(),
        stopped
    );
}

#[tokio::test(start_paused = true)]
async fn a_new_test_replaces_the_running_one() {
    let host = Arc::new(FakeHost::new());
    host.set_iperf(a_good_test());
    let service = Service::new(host.clone());
    speed(&service, Request::SpeedRun(request())).await.unwrap();
    tokio::time::sleep(Duration::from_millis(1500)).await;

    speed(&service, Request::SpeedRun(request())).await.unwrap();
    let test = finished(&service).await;

    assert_eq!(host.iperf_runs().len(), 2);
    assert_eq!(test.per_second.len(), 3, "only the new test's seconds");
}

#[tokio::test]
async fn a_missing_iperf3_or_bad_settings_are_refused() {
    let service = Service::new(Arc::new(FakeHost::new()));
    assert_eq!(
        speed(&service, Request::SpeedRun(request()))
            .await
            .unwrap_err()
            .code,
        "iperf_missing"
    );

    let host = Arc::new(FakeHost::new());
    host.set_iperf(a_good_test());
    let service = Service::new(host.clone());
    for (bad, code) in [
        (
            TestRequest {
                server: "-s".into(),
                ..request()
            },
            "invalid_server",
        ),
        (
            TestRequest {
                server: " ".into(),
                ..request()
            },
            "invalid_server",
        ),
        (
            TestRequest {
                port: 0,
                ..request()
            },
            "invalid_port",
        ),
        (
            TestRequest {
                seconds: 0,
                ..request()
            },
            "invalid_seconds",
        ),
        (
            TestRequest {
                streams: 0,
                ..request()
            },
            "invalid_streams",
        ),
    ] {
        assert_eq!(
            speed(&service, Request::SpeedRun(bad))
                .await
                .unwrap_err()
                .code,
            code
        );
    }
    assert!(host.iperf_runs().is_empty());
}
