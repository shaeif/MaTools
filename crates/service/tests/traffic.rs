//! Seam 1: Traffic through the service request interface, against the fake
//! host's adapter counters, clock and documents.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use matools_host::adapters::{Adapter, LinkStatus};
use matools_host::fake::FakeHost;
use matools_host::probes::UdpAnswer;
use matools_protocol::traffic::{AdapterSample, Speeds, TrafficSample, TrafficState};
use matools_protocol::{ErrorReply, Event, Reply, Request};
use matools_service::Service;

const ETHERNET: &str = "{ETH}";
const WIFI: &str = "{WIFI}";

fn adapter(id: &str, name: &str) -> Adapter {
    Adapter {
        id: id.into(),
        name: name.into(),
        description: name.into(),
        status: LinkStatus::Up,
        speed_bps: None,
        mac: None,
        dhcp: true,
        addresses: Vec::new(),
        gateway: None,
        dns: Vec::new(),
        dns_automatic: true,
    }
}

fn host() -> Arc<FakeHost> {
    let host = Arc::new(FakeHost::new());
    host.set_adapters(vec![adapter(ETHERNET, "Ethernet"), adapter(WIFI, "Wi-Fi")]);
    host
}

/// The next sample event.
async fn next_sample(events: &mut tokio::sync::broadcast::Receiver<Event>) -> TrafficSample {
    loop {
        if let Event::TrafficSample(sample) = events.recv().await.unwrap() {
            return sample;
        }
    }
}

fn of<'a>(sample: &'a TrafficSample, id: &str) -> &'a AdapterSample {
    sample.adapters.iter().find(|a| a.adapter_id == id).unwrap()
}

async fn state(service: &Service) -> TrafficState {
    match service.handle(Request::TrafficState).await.unwrap() {
        Reply::TrafficState(state) => state,
        other => panic!("expected the traffic state, got {other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn speeds_come_from_the_counters_every_second() {
    let host = host();
    let service = Service::new(host.clone());
    let mut events = service.subscribe();
    service.start_watching();

    let first = next_sample(&mut events).await;
    host.add_traffic(ETHERNET, 1_500_000, 125_000);
    let second = next_sample(&mut events).await;

    assert_eq!(of(&first, ETHERNET).now, None, "one reading is not a speed");
    assert_eq!(
        of(&second, ETHERNET).now,
        Some(Speeds {
            received_bps: 12_000_000.0,
            sent_bps: 1_000_000.0,
        })
    );
    assert_eq!(of(&second, WIFI).now.unwrap().received_bps, 0.0);
    assert_eq!(
        second
            .adapters
            .iter()
            .map(|a| a.adapter_id.as_str())
            .collect::<Vec<_>>(),
        [ETHERNET, WIFI],
        "in Windows' order"
    );
}

#[tokio::test(start_paused = true)]
async fn the_state_has_the_last_minute_and_todays_totals() {
    let host = host();
    let service = Service::new(host.clone());
    let mut events = service.subscribe();
    service.start_watching();
    next_sample(&mut events).await;

    for second in 1..=70u64 {
        host.add_traffic(ETHERNET, second * 1000, 10);
        next_sample(&mut events).await;
    }

    let now = state(&service).await;
    let ethernet = &now.adapters[0];
    assert_eq!(ethernet.history.len(), 60, "the last 60 seconds");
    assert_eq!(ethernet.history[0].received_bps, 11_000.0 * 8.0);
    assert_eq!(ethernet.history[59].received_bps, 70_000.0 * 8.0);
    assert_eq!(ethernet.sample.now, Some(ethernet.history[59]));
    assert_eq!(
        ethernet.sample.received_today,
        (1..=70u64).sum::<u64>() * 1000
    );
    assert_eq!(ethernet.sample.sent_today, 700);
}

#[tokio::test(start_paused = true)]
async fn counters_that_start_again_do_not_go_backwards() {
    let host = host();
    host.add_traffic(ETHERNET, 5_000_000, 0);
    let service = Service::new(host.clone());
    let mut events = service.subscribe();
    service.start_watching();
    next_sample(&mut events).await;

    host.reset_counters(ETHERNET);
    host.add_traffic(ETHERNET, 2_000, 0);
    let sample = next_sample(&mut events).await;

    assert_eq!(of(&sample, ETHERNET).now.unwrap().received_bps, 16_000.0);
    assert_eq!(of(&sample, ETHERNET).received_today, 2_000);
}

#[tokio::test(start_paused = true)]
async fn totals_start_again_at_local_midnight() {
    let host = host();
    // 2026-01-01 23:59:59 at UTC+2.
    host.set_utc_offset(2 * 3600);
    host.advance(Duration::from_secs(22 * 3600 - 1));
    let service = Service::new(host.clone());
    let mut events = service.subscribe();
    service.start_watching();
    next_sample(&mut events).await;
    host.add_traffic(ETHERNET, 1000, 0);
    assert_eq!(
        of(&next_sample(&mut events).await, ETHERNET).received_today,
        1000
    );

    host.advance(Duration::from_secs(2));
    host.add_traffic(ETHERNET, 300, 0);
    let after = next_sample(&mut events).await;

    assert_eq!(
        of(&after, ETHERNET).received_today,
        300,
        "a new day: only what came in since"
    );
    host.add_traffic(ETHERNET, 300, 0);
    assert_eq!(
        of(&next_sample(&mut events).await, ETHERNET).received_today,
        600
    );
}

#[tokio::test(start_paused = true)]
async fn todays_totals_last_through_a_service_restart_but_not_into_tomorrow() {
    let host = host();
    {
        let service = Service::new(host.clone());
        let mut events = service.subscribe();
        service.start_watching();
        next_sample(&mut events).await;
        for _ in 0..60 {
            host.add_traffic(WIFI, 100, 50);
            next_sample(&mut events).await;
        }
        service.shutdown();
    }
    host.reset_counters(WIFI); // the PC restarted

    let restarted = Service::new(host.clone());
    let mut events = restarted.subscribe();
    restarted.start_watching();
    let sample = next_sample(&mut events).await;
    assert_eq!(of(&sample, WIFI).received_today, 6_000);
    assert_eq!(of(&sample, WIFI).sent_today, 3_000);

    host.advance(Duration::from_secs(24 * 3600));
    let tomorrow = Service::new(host.clone());
    let mut events = tomorrow.subscribe();
    tomorrow.start_watching();
    assert_eq!(of(&next_sample(&mut events).await, WIFI).received_today, 0);
}

fn dns_reply(query: &[u8], kind: u16, data: &[u8]) -> UdpAnswer {
    let mut message = query[..query.len() - 11].to_vec();
    message[2] = 0x81;
    message[3] = 0x80;
    message[6..8].copy_from_slice(&[0, 1]);
    message[10..12].copy_from_slice(&[0, 0]);
    message.extend_from_slice(&[0xC0, 12]);
    message.extend_from_slice(&kind.to_be_bytes());
    message.extend_from_slice(&[0, 1, 0, 0, 0, 0]);
    message.extend_from_slice(&(data.len() as u16).to_be_bytes());
    message.extend_from_slice(data);
    UdpAnswer::Reply(message)
}

const OPENDNS: &str = "208.67.222.222:53";
const GOOGLE: &str = "216.239.32.10:53";

async fn public_ip(service: &Service) -> Result<IpAddr, ErrorReply> {
    match service.handle(Request::TrafficPublicIp).await? {
        Reply::TrafficPublicIp(reply) => Ok(reply.address),
        other => panic!("expected the public IP, got {other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn nothing_outside_is_asked_until_the_public_ip_is_wanted() {
    let host = host();
    host.set_udp_server(OPENDNS.parse().unwrap(), |query| {
        dns_reply(query, 1, &[198, 51, 100, 24])
    });
    let service = Service::new(host.clone());
    let mut events = service.subscribe();
    service.start_watching();
    for _ in 0..5 {
        next_sample(&mut events).await;
    }
    state(&service).await;
    assert!(host.recorded_udp_probes().is_empty());

    let address = public_ip(&service).await.unwrap();

    assert_eq!(address, "198.51.100.24".parse::<IpAddr>().unwrap());
    let asked: Vec<SocketAddr> = host.recorded_udp_probes().iter().map(|p| p.0).collect();
    assert_eq!(asked, [OPENDNS.parse::<SocketAddr>().unwrap()]);
}

#[tokio::test(start_paused = true)]
async fn google_is_asked_when_opendns_is_silent() {
    let host = host();
    host.set_udp_server(GOOGLE.parse().unwrap(), |query| {
        dns_reply(query, 16, b"\x0D198.51.100.24")
    });
    let service = Service::new(host);

    assert_eq!(
        public_ip(&service).await.unwrap(),
        "198.51.100.24".parse::<IpAddr>().unwrap()
    );
}

#[tokio::test(start_paused = true)]
async fn the_public_ip_can_be_unknown() {
    let service = Service::new(host());

    assert_eq!(
        public_ip(&service).await.unwrap_err().code,
        "public_ip_unknown"
    );
}
