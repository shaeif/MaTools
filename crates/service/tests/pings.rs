//! Seam 1: continuous pings through the service request interface, against
//! the fake host. Time is paused, so intervals are exact.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use matools_host::fake::FakeHost;
use matools_protocol::ping::{
    AddTarget, PingState, PingTarget, RemoveTarget, SetInterval, SetRunning,
};
use matools_protocol::{ErrorReply, Event, Reply, Request};
use matools_service::Service;
use tokio::sync::broadcast::Receiver;
use tokio::time::Instant;

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn ms(n: u64) -> Option<Duration> {
    Some(Duration::from_millis(n))
}

async fn ping(service: &Service, request: Request) -> Result<PingState, ErrorReply> {
    match service.handle(request).await? {
        Reply::PingState(state) => Ok(state),
        other => panic!("expected the ping state, got {other:?}"),
    }
}

async fn add(service: &Service, target: &str) -> PingTarget {
    ping(
        service,
        Request::PingAdd(AddTarget {
            target: target.into(),
        }),
    )
    .await
    .unwrap()
    .targets
    .pop()
    .unwrap()
}

/// The next result for target `id`, with when it came.
async fn next_result(events: &mut Receiver<Event>, id: u64) -> (PingTarget, Instant) {
    loop {
        if let Event::PingResult(target) = events.recv().await.unwrap()
            && target.id == id
        {
            return (target, Instant::now());
        }
    }
}

#[tokio::test(start_paused = true)]
async fn several_targets_are_pinged_together_at_the_interval() {
    let host = Arc::new(FakeHost::new());
    host.set_echo_reply(ip("192.168.50.1"), Duration::from_micros(1_240));
    host.set_echo_reply(ip("1.1.1.1"), Duration::from_millis(14));
    let service = Service::new(host);
    let mut events = service.subscribe();

    let gateway = add(&service, "192.168.50.1").await;
    let dns = add(&service, "1.1.1.1").await;
    let mut gateway_times = Vec::new();
    let mut dns_times = Vec::new();
    for _ in 0..3 {
        gateway_times.push(next_result(&mut events, gateway.id).await.1);
    }
    let mut events = service.subscribe();
    let (latest_dns, at) = next_result(&mut events, dns.id).await;
    dns_times.push(at);
    dns_times.push(next_result(&mut events, dns.id).await.1);

    assert_eq!(gateway_times[1] - gateway_times[0], Duration::from_secs(1));
    assert_eq!(gateway_times[2] - gateway_times[1], Duration::from_secs(1));
    assert_eq!(dns_times[1] - dns_times[0], Duration::from_secs(1));
    assert_eq!(latest_dns.last_ms, Some(14.0));
    let state = ping(&service, Request::PingState).await.unwrap();
    assert_eq!(state.targets.len(), 2);
    assert_eq!(state.targets[0].last_ms, Some(1.2));
}

#[tokio::test(start_paused = true)]
async fn average_and_loss_count_replies_and_timeouts() {
    let host = Arc::new(FakeHost::new());
    host.set_echo_answers(ip("10.0.0.7"), &[ms(2), None, ms(4), None]);
    let service = Service::new(host);
    let mut events = service.subscribe();

    let target = add(&service, "10.0.0.7").await;
    let mut latest = target.clone();
    for _ in 0..4 {
        latest = next_result(&mut events, target.id).await.0;
    }

    assert_eq!(latest.sent, 4);
    assert_eq!(latest.received, 2);
    assert_eq!(latest.average_ms, Some(3.0));
    assert_eq!(latest.last_ms, None);
    assert_eq!(latest.history, [Some(2.0), None, Some(4.0), None]);
}

#[tokio::test(start_paused = true)]
async fn the_history_keeps_the_latest_sixty() {
    let host = Arc::new(FakeHost::new());
    host.set_echo_reply(ip("10.0.0.7"), Duration::from_millis(1));
    let service = Service::new(host);
    let mut events = service.subscribe();
    ping(
        &service,
        Request::PingSetInterval(SetInterval { interval_ms: 100 }),
    )
    .await
    .unwrap();

    let target = add(&service, "10.0.0.7").await;
    let mut latest = target.clone();
    for _ in 0..65 {
        latest = next_result(&mut events, target.id).await.0;
    }

    assert_eq!(latest.sent, 65);
    assert_eq!(latest.history.len(), 60);
}

#[tokio::test(start_paused = true)]
async fn a_host_name_is_resolved_and_an_unknown_one_refused() {
    let host = Arc::new(FakeHost::new());
    host.set_dns("printer.lab", &[ip("fe80::5"), ip("10.0.0.5")]);
    let service = Service::new(host);

    let printer = add(&service, "printer.lab").await;
    let unknown = ping(
        &service,
        Request::PingAdd(AddTarget {
            target: "nothing.lab".into(),
        }),
    )
    .await
    .unwrap_err();
    let blank = ping(
        &service,
        Request::PingAdd(AddTarget {
            target: "  ".into(),
        }),
    )
    .await
    .unwrap_err();

    assert_eq!(printer.target, "printer.lab");
    assert_eq!(printer.address, ip("10.0.0.5"), "IPv4 first");
    assert_eq!(unknown.code, "unknown_host");
    assert_eq!(blank.code, "invalid_target");
}

#[tokio::test(start_paused = true)]
async fn the_interval_can_be_changed() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host);
    let mut events = service.subscribe();
    let target = add(&service, "10.0.0.7").await;
    next_result(&mut events, target.id).await;

    let state = ping(
        &service,
        Request::PingSetInterval(SetInterval { interval_ms: 5000 }),
    )
    .await
    .unwrap();
    let first = next_result(&mut events, target.id).await.1;
    let second = next_result(&mut events, target.id).await.1;

    assert_eq!(state.interval_ms, 5000);
    assert_eq!(second - first, Duration::from_secs(5));
    let refused = ping(
        &service,
        Request::PingSetInterval(SetInterval { interval_ms: 10 }),
    )
    .await
    .unwrap_err();
    assert_eq!(refused.code, "invalid_interval");
}

#[tokio::test(start_paused = true)]
async fn stop_all_pauses_every_target_and_start_resumes() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());
    let mut events = service.subscribe();
    let a = add(&service, "10.0.0.1").await;
    add(&service, "10.0.0.2").await;
    next_result(&mut events, a.id).await;

    let stopped = ping(
        &service,
        Request::PingSetRunning(SetRunning { running: false }),
    )
    .await
    .unwrap();
    let echoes = host.recorded_echoes().len();
    tokio::time::sleep(Duration::from_secs(10)).await;

    assert!(!stopped.running);
    assert_eq!(host.recorded_echoes().len(), echoes);

    ping(
        &service,
        Request::PingSetRunning(SetRunning { running: true }),
    )
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(host.recorded_echoes().len() >= echoes + 2);
}

#[tokio::test(start_paused = true)]
async fn a_removed_target_is_no_longer_pinged() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());
    let mut events = service.subscribe();
    let gone = add(&service, "10.0.0.9").await;
    let kept = add(&service, "10.0.0.1").await;
    next_result(&mut events, gone.id).await;

    let state = ping(&service, Request::PingRemove(RemoveTarget { id: gone.id }))
        .await
        .unwrap();
    let before = host
        .recorded_echoes()
        .iter()
        .filter(|a| **a == ip("10.0.0.9"))
        .count();
    tokio::time::sleep(Duration::from_secs(5)).await;

    assert_eq!(
        state.targets.iter().map(|t| t.id).collect::<Vec<_>>(),
        [kept.id]
    );
    assert_eq!(
        host.recorded_echoes()
            .iter()
            .filter(|a| **a == ip("10.0.0.9"))
            .count(),
        before
    );
}

#[tokio::test(start_paused = true)]
async fn targets_and_interval_come_back_paused_after_a_restart() {
    let host = Arc::new(FakeHost::new());
    host.set_echo_reply(ip("192.168.50.1"), Duration::from_millis(1));
    let before = Service::new(host.clone());
    add(&before, "192.168.50.1").await;
    let removed = add(&before, "10.0.0.9").await;
    let set = Request::PingSetInterval(SetInterval { interval_ms: 500 });
    ping(&before, set).await.unwrap();
    let remove = Request::PingRemove(RemoveTarget { id: removed.id });
    ping(&before, remove).await.unwrap();
    drop(before);

    let after = Service::new(host);
    let mut events = after.subscribe();
    let state = ping(&after, Request::PingState).await.unwrap();

    assert!(!state.running, "nothing is pinged until the user asks");
    assert_eq!(state.interval_ms, 500);
    assert_eq!(state.targets.len(), 1);
    assert_eq!(state.targets[0].target, "192.168.50.1");
    assert_eq!(state.targets[0].sent, 0);
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(events.try_recv().is_err(), "no ping was sent");

    let start = Request::PingSetRunning(SetRunning { running: true });
    let id = ping(&after, start).await.unwrap().targets[0].id;
    assert_eq!(next_result(&mut events, id).await.0.last_ms, Some(1.0));
}

#[tokio::test(start_paused = true)]
async fn adding_a_target_after_a_restart_starts_the_others_too() {
    let host = Arc::new(FakeHost::new());
    add(&Service::new(host.clone()), "192.168.50.1").await;

    let after = Service::new(host);
    let mut events = after.subscribe();
    add(&after, "10.0.0.9").await;

    let state = ping(&after, Request::PingState).await.unwrap();
    assert!(state.running);
    next_result(&mut events, state.targets[0].id).await;
}

#[tokio::test(start_paused = true)]
async fn a_host_name_is_looked_up_again_after_a_restart() {
    let host = Arc::new(FakeHost::new());
    host.set_dns("printer.lab", &[ip("10.0.0.5")]);
    add(&Service::new(host.clone()), "printer.lab").await;
    host.set_dns("printer.lab", &[ip("10.0.0.6")]);

    let after = Service::new(host);
    let start = Request::PingSetRunning(SetRunning { running: true });
    let state = ping(&after, start).await.unwrap();

    assert_eq!(state.targets[0].address, ip("10.0.0.6"));
}
