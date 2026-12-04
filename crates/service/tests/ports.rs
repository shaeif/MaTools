//! Seam 1: Port Check through the service request interface, against the
//! fake host's ports.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use matools_host::fake::FakeHost;
use matools_host::probes::UdpAnswer;
use matools_protocol::ports::{PortCheckRequest, PortCheckState, PortStatus, Transport};
use matools_protocol::{ErrorReply, Event, Reply, Request};
use matools_service::Service;

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn at(port: u16) -> SocketAddr {
    SocketAddr::new(ip("192.168.50.2"), port)
}

fn request(host: &str, ports: &[u16], protocol: Transport) -> Request {
    Request::PortsCheck(PortCheckRequest {
        host: host.into(),
        ports: ports.to_vec(),
        protocol,
    })
}

async fn ports(service: &Service, request: Request) -> Result<PortCheckState, ErrorReply> {
    match service.handle(request).await? {
        Reply::PortsState(state) => Ok(state),
        other => panic!("expected the port check, got {other:?}"),
    }
}

/// Checks to the end and returns how it ended.
async fn checked(service: &Service, request: Request) -> PortCheckState {
    let mut events = service.subscribe();
    assert!(ports(service, request).await.unwrap().running);
    loop {
        if let Event::PortsChanged(state) = events.recv().await.unwrap()
            && !state.running
        {
            return state;
        }
    }
}

fn statuses(state: &PortCheckState) -> Vec<(u16, PortStatus)> {
    state.results.iter().map(|r| (r.port, r.status)).collect()
}

#[tokio::test]
async fn tcp_ports_are_told_apart_as_open_closed_or_filtered() {
    let host = Arc::new(FakeHost::new());
    host.set_open_port(at(80), Duration::from_millis(3));
    host.set_open_port(at(443), Duration::from_millis(4));
    host.set_closed_port(at(3389));
    host.set_web_page(
        at(80),
        false,
        b"HTTP/1.1 200 OK\r\n\r\n<html><title>Router login</title></html>",
    );
    let service = Service::new(host);

    let state = checked(
        &service,
        request("192.168.50.2", &[80, 443, 3389, 8080], Transport::Tcp),
    )
    .await;

    assert_eq!(
        statuses(&state),
        [
            (80, PortStatus::Open),
            (443, PortStatus::Open),
            (3389, PortStatus::Closed),
            (8080, PortStatus::Filtered),
        ]
    );
    let web = &state.results[0];
    assert_eq!(web.service.as_deref(), Some("HTTP"));
    assert_eq!(web.title.as_deref(), Some("Router login"));
    assert_eq!(web.time_ms, Some(3.0));
    assert_eq!(state.results[2].service.as_deref(), Some("Remote Desktop"));
    assert_eq!(state.results[3].time_ms, None);
}

#[tokio::test]
async fn udp_ports_answer_refuse_or_stay_silent() {
    let host = Arc::new(FakeHost::new());
    host.set_udp_port(at(53), UdpAnswer::Reply(vec![0x4D, 0x54, 0x81, 0x80]));
    host.set_udp_port(at(69), UdpAnswer::Unreachable);
    let service = Service::new(host.clone());

    let state = checked(
        &service,
        request("192.168.50.2", &[53, 69, 514], Transport::Udp),
    )
    .await;

    assert_eq!(
        statuses(&state),
        [
            (53, PortStatus::Open),
            (69, PortStatus::Closed),
            (514, PortStatus::Filtered),
        ]
    );
    let dns_probe = host
        .recorded_udp_probes()
        .into_iter()
        .find(|(to, _)| *to == at(53))
        .unwrap()
        .1;
    assert_eq!(
        &dns_probe[4..6],
        [0, 1],
        "a DNS question, so a DNS server answers"
    );
}

#[tokio::test]
async fn results_stream_in_and_stay_in_the_order_asked() {
    let host = Arc::new(FakeHost::new());
    host.set_dns("nas.lab", &[ip("192.168.50.2")]);
    let service = Service::new(host);
    let mut events = service.subscribe();

    let started = ports(
        &service,
        request("nas.lab", &[22, 21, 22, 23], Transport::Tcp),
    )
    .await
    .unwrap();
    let mut counts = Vec::new();
    let last = loop {
        if let Event::PortsChanged(state) = events.recv().await.unwrap() {
            counts.push(state.results.len());
            if !state.running {
                break state;
            }
        }
    };

    assert_eq!(started.address, Some(ip("192.168.50.2")));
    assert_eq!(started.ports, [22, 21, 23], "each port once");
    counts.dedup();
    assert_eq!(counts, [0, 1, 2, 3]);
    assert_eq!(
        last.results.iter().map(|r| r.port).collect::<Vec<_>>(),
        [22, 21, 23]
    );
}

#[tokio::test]
async fn stopping_keeps_the_results_so_far() {
    let host = Arc::new(FakeHost::new());
    host.set_probe_delay(Duration::from_millis(50));
    let service = Service::new(host);
    let mut events = service.subscribe();
    let many: Vec<u16> = (1..=200).collect();
    ports(&service, request("192.168.50.2", &many, Transport::Tcp))
        .await
        .unwrap();
    while !matches!(events.recv().await.unwrap(), Event::PortsChanged(s) if !s.results.is_empty()) {
    }

    let stopped = ports(&service, Request::PortsStop).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;

    assert!(!stopped.running);
    assert!(!stopped.results.is_empty() && stopped.results.len() < 200);
    assert_eq!(ports(&service, Request::PortsState).await.unwrap(), stopped);
}

#[tokio::test]
async fn what_cannot_be_checked_is_refused() {
    let service = Service::new(Arc::new(FakeHost::new()));
    let too_many: Vec<u16> = (1..=1025).collect();

    for (request, code) in [
        (request("", &[80], Transport::Tcp), "invalid_target"),
        (
            request("nowhere.lab", &[80], Transport::Tcp),
            "unknown_host",
        ),
        (request("10.0.0.1", &[], Transport::Tcp), "invalid_ports"),
        (request("10.0.0.1", &[0], Transport::Udp), "invalid_ports"),
        (
            request("10.0.0.1", &too_many, Transport::Tcp),
            "invalid_ports",
        ),
    ] {
        assert_eq!(ports(&service, request).await.unwrap_err().code, code);
    }
}

#[tokio::test]
async fn the_ports_this_pc_listens_on_are_listed_with_their_programs() {
    use matools_host::listeners::{Listener, Protocol};
    use matools_protocol::ports::ListeningPort;
    let host = Arc::new(FakeHost::new());
    let listener =
        |protocol, address: &str, port, pid, program: &str, services: &[&str]| Listener {
            protocol,
            address: ip(address),
            port,
            pid,
            program: Some(program.into()),
            services: services.iter().map(|s| s.to_string()).collect(),
        };
    host.set_listening(&[
        listener(
            Protocol::Udp,
            "0.0.0.0",
            514,
            900,
            "matools-service.exe",
            &["MaTools Service"],
        ),
        listener(
            Protocol::Tcp,
            "0.0.0.0",
            3389,
            1200,
            "svchost.exe",
            &["Remote Desktop Services"],
        ),
        listener(Protocol::Tcp, "::", 445, 4, "System", &[]),
        listener(Protocol::Tcp, "0.0.0.0", 445, 4, "System", &[]),
        listener(Protocol::Udp, "0.0.0.0", 445, 4, "System", &[]),
        // mDNS: two programs, one with two identical sockets.
        listener(Protocol::Udp, "0.0.0.0", 5353, 700, "chrome.exe", &[]),
        listener(
            Protocol::Udp,
            "0.0.0.0",
            5353,
            300,
            "svchost.exe",
            &["DNS Client"],
        ),
        listener(Protocol::Udp, "0.0.0.0", 5353, 700, "chrome.exe", &[]),
    ]);
    let service = Service::new(host);

    let Reply::PortsListening(reply) = service.handle(Request::PortsListening).await.unwrap()
    else {
        panic!("expected the listening ports");
    };

    let order: Vec<(u16, Transport, IpAddr)> = reply
        .ports
        .iter()
        .map(|p| (p.port, p.protocol, p.address))
        .collect();
    assert_eq!(
        order,
        [
            (445, Transport::Tcp, ip("0.0.0.0")),
            (445, Transport::Tcp, ip("::")),
            (445, Transport::Udp, ip("0.0.0.0")),
            (514, Transport::Udp, ip("0.0.0.0")),
            (3389, Transport::Tcp, ip("0.0.0.0")),
            (5353, Transport::Udp, ip("0.0.0.0")),
            (5353, Transport::Udp, ip("0.0.0.0")),
        ]
    );
    assert_eq!(reply.ports[5].pid, 300);
    assert_eq!(reply.ports[6].pid, 700, "each socket once");
    assert_eq!(
        reply.ports[4],
        ListeningPort {
            protocol: Transport::Tcp,
            address: ip("0.0.0.0"),
            port: 3389,
            pid: 1200,
            program: Some("svchost.exe".into()),
            services: vec!["Remote Desktop Services".into()],
        }
    );
}
