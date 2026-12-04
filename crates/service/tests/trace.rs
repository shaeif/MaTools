//! Seam 1: Traceroute through the service request interface, against the
//! fake host's routes.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use matools_host::fake::FakeHost;
use matools_protocol::ping::{Hop, TraceRequest, TraceState};
use matools_protocol::{ErrorReply, Event, Reply, Request};
use matools_service::Service;

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn request(target: &str, max_hops: u8) -> Request {
    Request::TraceStart(TraceRequest {
        target: target.into(),
        max_hops,
    })
}

async fn trace(service: &Service, request: Request) -> Result<TraceState, ErrorReply> {
    match service.handle(request).await? {
        Reply::TraceState(state) => Ok(state),
        other => panic!("expected the trace state, got {other:?}"),
    }
}

/// Traces to the end and returns how it ended.
async fn traced(service: &Service, target: &str, max_hops: u8) -> TraceState {
    let mut events = service.subscribe();
    let started = trace(service, request(target, max_hops)).await.unwrap();
    assert!(started.running);
    loop {
        if let Event::TraceChanged(state) = events.recv().await.unwrap()
            && !state.running
        {
            return state;
        }
    }
}

fn hop(ttl: u8, address: Option<&str>, name: Option<&str>, time_ms: Option<f64>) -> Hop {
    Hop {
        ttl,
        address: address.map(ip),
        name: name.map(str::to_string),
        time_ms,
    }
}

#[tokio::test(start_paused = true)]
async fn hops_are_listed_in_order_with_address_name_and_time_until_the_target() {
    let host = Arc::new(FakeHost::new());
    let google = ip("142.250.74.46");
    host.set_dns("google.com", &[google]);
    host.set_route(
        google,
        &[
            Some(ip("192.168.50.1")),
            Some(ip("10.20.0.1")),
            None,
            Some(ip("198.51.100.17")),
        ],
    );
    host.set_echo_reply(google, Duration::from_millis(18));
    host.set_reverse_dns(ip("192.168.50.1"), "gateway");
    host.set_reverse_dns(ip("198.51.100.17"), "core1.isp.example");
    host.set_reverse_dns(google, "fra16s52-in-f14.1e100.net");
    let service = Service::new(host);

    let state = traced(&service, "google.com", 30).await;

    assert_eq!(state.target.as_deref(), Some("google.com"));
    assert_eq!(state.address, Some(google));
    assert_eq!(
        state.hops,
        [
            hop(1, Some("192.168.50.1"), Some("gateway"), Some(1.0)),
            hop(2, Some("10.20.0.1"), None, Some(2.0)),
            hop(3, None, None, None),
            hop(
                4,
                Some("198.51.100.17"),
                Some("core1.isp.example"),
                Some(4.0)
            ),
            hop(
                5,
                Some("142.250.74.46"),
                Some("fra16s52-in-f14.1e100.net"),
                Some(18.0)
            ),
        ]
    );
    assert!(state.reached);
}

#[tokio::test(start_paused = true)]
async fn a_target_that_never_answers_is_traced_to_the_hop_limit() {
    let host = Arc::new(FakeHost::new());
    host.set_route(ip("10.9.9.9"), &[Some(ip("10.0.0.1"))]);
    let service = Service::new(host);

    let state = traced(&service, "10.9.9.9", 5).await;

    assert_eq!(state.hops.len(), 5);
    assert_eq!(state.hops[0].address, Some(ip("10.0.0.1")));
    assert!(state.hops[1..].iter().all(|h| h.address.is_none()));
    assert!(!state.reached);
}

#[tokio::test(start_paused = true)]
async fn hops_stream_in_as_they_answer() {
    let host = Arc::new(FakeHost::new());
    host.set_route(ip("10.0.0.9"), &[Some(ip("10.0.0.1"))]);
    host.set_echo_reply(ip("10.0.0.9"), Duration::from_millis(3));
    let service = Service::new(host);
    let mut events = service.subscribe();

    trace(&service, request("10.0.0.9", 30)).await.unwrap();

    let mut counts = Vec::new();
    loop {
        if let Event::TraceChanged(state) = events.recv().await.unwrap() {
            counts.push(state.hops.len());
            if !state.running {
                break;
            }
        }
    }
    counts.dedup();
    assert_eq!(counts, [0, 1, 2], "started, then one hop at a time");
}

#[tokio::test(start_paused = true)]
async fn stopping_keeps_the_hops_so_far() {
    let host = Arc::new(FakeHost::new());
    host.set_probe_delay(Duration::from_secs(1));
    let service = Service::new(host);
    let mut events = service.subscribe();
    trace(&service, request("10.9.9.9", 30)).await.unwrap();
    while !matches!(events.recv().await.unwrap(), Event::TraceChanged(s) if s.hops.len() == 2) {}

    let stopped = trace(&service, Request::TraceStop).await.unwrap();
    tokio::time::sleep(Duration::from_secs(10)).await;

    assert!(!stopped.running);
    assert_eq!(stopped.hops.len(), 2);
    assert_eq!(trace(&service, Request::TraceState).await.unwrap(), stopped);
}

#[tokio::test(start_paused = true)]
async fn what_cannot_be_traced_is_refused() {
    let service = Service::new(Arc::new(FakeHost::new()));

    for (request, code) in [
        (request("nowhere.lab", 30), "unknown_host"),
        (request("", 30), "invalid_target"),
        (request("10.0.0.1", 0), "invalid_max_hops"),
        (request("10.0.0.1", 65), "invalid_max_hops"),
    ] {
        assert_eq!(trace(&service, request).await.unwrap_err().code, code);
    }
}
