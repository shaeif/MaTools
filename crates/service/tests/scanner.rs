//! Seam 1: the IP Scanner through the service request interface, against
//! the fake host. Which addresses answer ping or accept connections is set
//! on the fake; how many were probed at once is read back from it.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use matools_host::adapters::{Adapter as HostAdapter, Ipv4Interface, LinkStatus};
use matools_host::fake::FakeHost;
use matools_netlogic::netbios;
use matools_protocol::scanner::{Device, FoundBy, ScanSettings, ScanState};
use matools_protocol::{ErrorReply, Event, Reply, Request};
use matools_service::Service;
use tokio::sync::broadcast::Receiver;

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn settings(target: &str) -> ScanSettings {
    ScanSettings {
        target: target.into(),
        ports: vec![22, 80, 443],
        concurrency: 64,
    }
}

async fn scanner(service: &Service, request: Request) -> Result<ScanState, ErrorReply> {
    match service.handle(request).await? {
        Reply::ScannerState(state) => Ok(state),
        other => panic!("expected the scanner state, got {other:?}"),
    }
}

/// Waits for the scan to end and returns the state it ended in.
async fn finished(events: &mut Receiver<Event>) -> ScanState {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Event::ScannerChanged(state) = events.recv().await.unwrap()
                && !state.running
            {
                return state;
            }
        }
    })
    .await
    .expect("the scan should finish")
}

/// Scans `target` to the end.
async fn scan(service: &Service, settings: ScanSettings) -> ScanState {
    let mut events = service.subscribe();
    let started = scanner(service, Request::ScannerStart(settings))
        .await
        .unwrap();
    assert!(started.running);
    finished(&mut events).await
}

#[tokio::test]
async fn a_cidr_block_is_scanned_and_devices_answering_ping_are_found_with_mac_and_time() {
    let host = Arc::new(FakeHost::new());
    host.set_echo_reply(ip("192.168.50.2"), Duration::from_micros(2_340));
    host.set_neighbor(ip("192.168.50.2"), [0x00, 0x1A, 0x2B, 0x3C, 0x4D, 0x5E]);
    let service = Service::new(host.clone());

    let state = scan(&service, settings("192.168.50.0/29")).await;

    assert_eq!(
        state.devices,
        [Device {
            address: ip("192.168.50.2"),
            mac: Some("00-1A-2B-3C-4D-5E".into()),
            response_ms: 2.3,
            found_by: FoundBy::Ping,
            open_ports: vec![],
            hostname: None,
            vendor: Some("Ayecom Technology Co., Ltd.".into()),
            web_title: None,
            other_macs: vec![],
        }]
    );
    assert_eq!(state.progress.checked, 6);
    assert_eq!(state.progress.total, 6);
    assert_eq!(state.progress.found, 1);
    assert!(!state.stopped);
    assert!(state.finished_at.is_some());
    assert_eq!(
        host.recorded_echoes(),
        (1..=6)
            .map(|n| ip(&format!("192.168.50.{n}")))
            .collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn a_device_that_blocks_ping_is_found_by_an_open_port() {
    let host = Arc::new(FakeHost::new());
    host.set_open_port(
        SocketAddr::new(ip("10.0.0.5"), 443),
        Duration::from_millis(7),
    );
    host.set_open_port(
        SocketAddr::new(ip("10.0.0.5"), 80),
        Duration::from_millis(9),
    );
    let service = Service::new(host);

    let state = scan(&service, settings("10.0.0.1-10.0.0.9")).await;

    assert_eq!(
        state.devices,
        [Device {
            address: ip("10.0.0.5"),
            mac: None,
            response_ms: 7.0,
            found_by: FoundBy::Tcp,
            open_ports: vec![80, 443],
            hostname: None,
            vendor: None,
            web_title: None,
            other_macs: vec![],
        }]
    );
}

#[tokio::test]
async fn a_device_gets_its_hostname_vendor_and_web_page_title() {
    let host = Arc::new(FakeHost::new());
    let nas = ip("10.0.0.7");
    host.set_echo_reply(nas, Duration::from_millis(1));
    host.set_neighbor(nas, [0xB8, 0x27, 0xEB, 0x12, 0x34, 0x56]);
    host.set_reverse_dns(nas, "nas.lab.example");
    host.set_open_port(SocketAddr::new(nas, 80), Duration::from_millis(1));
    host.set_web_page(
        SocketAddr::new(nas, 80),
        false,
        b"<html><head><title>Lab NAS &amp; Backup</title></head></html>",
    );
    let service = Service::new(host);

    let state = scan(&service, settings("10.0.0.7")).await;

    let device = &state.devices[0];
    assert_eq!(device.hostname.as_deref(), Some("nas.lab.example"));
    assert_eq!(device.vendor.as_deref(), Some("Raspberry Pi Foundation"));
    assert_eq!(device.web_title.as_deref(), Some("Lab NAS & Backup"));
    assert_eq!(device.open_ports, [80]);
}

#[tokio::test]
async fn without_reverse_dns_the_netbios_name_is_used() {
    let host = Arc::new(FakeHost::new());
    let printer = ip("10.0.0.8");
    host.set_echo_reply(printer, Duration::from_millis(1));
    host.set_udp_answer(SocketAddr::new(printer, 137), |query| {
        netbios::status_answer(
            u16::from_be_bytes([query[0], query[1]]),
            &[("WORKGROUP", 0x00, true), ("PRINTER-2", 0x00, false)],
        )
    });
    let service = Service::new(host);

    let state = scan(&service, settings("10.0.0.8")).await;

    assert_eq!(state.devices[0].hostname.as_deref(), Some("PRINTER-2"));
}

#[tokio::test]
async fn the_title_comes_from_the_first_web_port_that_has_one_over_https_too() {
    let host = Arc::new(FakeHost::new());
    let switch = ip("10.0.0.9");
    for port in [80, 443] {
        host.set_open_port(SocketAddr::new(switch, port), Duration::from_millis(1));
    }
    // Port 80 answers without a title; HTTPS has the login page.
    host.set_web_page(SocketAddr::new(switch, 80), false, b"<html>moved</html>");
    host.set_web_page(
        SocketAddr::new(switch, 443),
        true,
        b"<title>GS308E Login</title>",
    );
    let service = Service::new(host);

    let state = scan(&service, settings("10.0.0.9")).await;

    assert_eq!(state.devices[0].web_title.as_deref(), Some("GS308E Login"));
    assert_eq!(state.devices[0].hostname, None);
}

#[tokio::test]
async fn addresses_that_did_not_answer_are_listed_up_to_a_limit() {
    let host = Arc::new(FakeHost::new());
    host.set_echo_reply(ip("10.0.0.2"), Duration::from_millis(1));
    let service = Service::new(host);

    let small = scan(&service, settings("10.0.0.1-4")).await;
    let large = scan(&service, settings("10.0.0.0/19")).await;

    assert_eq!(
        small.unanswered,
        ["10.0.0.1", "10.0.0.3", "10.0.0.4"].map(ip)
    );
    assert!(!small.unanswered_capped);
    assert_eq!(large.unanswered.len(), 4096);
    assert!(large.unanswered_capped);
}

#[tokio::test]
async fn a_second_mac_answering_for_an_address_is_an_ip_conflict() {
    let host = Arc::new(FakeHost::new());
    let shared = ip("10.0.0.50");
    host.set_echo_reply(shared, Duration::from_millis(1));
    host.set_neighbors_in_turn(
        shared,
        &[
            [0x00, 0x11, 0x22, 0x33, 0x44, 0x55],
            [0x00, 0x11, 0x22, 0x99, 0x99, 0x99],
        ],
    );
    host.set_echo_reply(ip("10.0.0.51"), Duration::from_millis(1));
    host.set_neighbor(ip("10.0.0.51"), [0x00, 0x11, 0x22, 0x33, 0x44, 0x66]);
    let service = Service::new(host);

    let state = scan(&service, settings("10.0.0.50-51")).await;

    assert_eq!(state.devices[0].mac.as_deref(), Some("00-11-22-33-44-55"));
    assert_eq!(state.devices[0].other_macs, ["00-11-22-99-99-99"]);
    assert!(state.devices[1].other_macs.is_empty());
}

#[tokio::test]
async fn short_ranges_single_addresses_and_ipv6_are_scanned_in_the_order_typed() {
    let host = Arc::new(FakeHost::new());
    host.set_echo_reply(ip("fe80::1"), Duration::from_millis(1));
    let service = Service::new(host.clone());

    let state = scan(
        &service,
        ScanSettings {
            concurrency: 1,
            ..settings("10.0.0.9, 10.0.0.1-3 fe80::1")
        },
    )
    .await;

    assert_eq!(
        host.recorded_echoes(),
        ["10.0.0.9", "10.0.0.1", "10.0.0.2", "10.0.0.3", "fe80::1"].map(ip)
    );
    assert_eq!(state.devices.len(), 1);
    assert_eq!(state.devices[0].address, ip("fe80::1"));
}

#[tokio::test]
async fn devices_stream_in_as_they_are_found() {
    let host = Arc::new(FakeHost::new());
    host.set_echo_reply(ip("10.0.0.3"), Duration::from_millis(1));
    host.set_echo_reply(ip("10.0.0.1"), Duration::from_millis(1));
    let service = Service::new(host);
    let mut events = service.subscribe();

    scanner(&service, Request::ScannerStart(settings("10.0.0.1-4")))
        .await
        .unwrap();

    let mut found = Vec::new();
    loop {
        match events.recv().await.unwrap() {
            Event::ScannerFound(device) => found.push(device.address),
            Event::ScannerChanged(state) if !state.running => {
                assert_eq!(
                    state.devices.iter().map(|d| d.address).collect::<Vec<_>>(),
                    [ip("10.0.0.1"), ip("10.0.0.3")],
                    "kept in address order"
                );
                break;
            }
            _ => {}
        }
    }
    found.sort();
    assert_eq!(found, [ip("10.0.0.1"), ip("10.0.0.3")]);
}

#[tokio::test]
async fn no_more_addresses_are_checked_at_once_than_chosen() {
    let host = Arc::new(FakeHost::new());
    host.set_probe_delay(Duration::from_millis(5));
    let service = Service::new(host.clone());

    scan(
        &service,
        ScanSettings {
            concurrency: 5,
            ..settings("10.0.0.0/26")
        },
    )
    .await;

    assert_eq!(host.recorded_max_addresses_in_flight(), 5);
}

#[tokio::test]
async fn stop_keeps_what_was_found_and_checks_nothing_more() {
    let host = Arc::new(FakeHost::new());
    host.set_probe_delay(Duration::from_millis(20));
    host.set_echo_reply(ip("10.0.0.1"), Duration::from_millis(1));
    let service = Service::new(host.clone());
    let mut events = service.subscribe();
    scanner(
        &service,
        Request::ScannerStart(ScanSettings {
            concurrency: 1,
            ..settings("10.0.0.1-200")
        }),
    )
    .await
    .unwrap();
    while !matches!(events.recv().await.unwrap(), Event::ScannerFound(_)) {}

    let stopped = scanner(&service, Request::ScannerStop).await.unwrap();
    let echoes = host.recorded_echoes().len();
    tokio::time::sleep(Duration::from_millis(100)).await;

    assert!(!stopped.running);
    assert!(stopped.stopped);
    assert_eq!(stopped.devices.len(), 1);
    assert!(stopped.progress.checked < 200);
    assert_eq!(stopped.progress.total, 200);
    assert_eq!(host.recorded_echoes().len(), echoes);
    assert_eq!(
        scanner(&service, Request::ScannerState).await.unwrap(),
        stopped
    );
}

#[tokio::test]
async fn a_new_scan_replaces_the_running_one() {
    let host = Arc::new(FakeHost::new());
    host.set_probe_delay(Duration::from_millis(20));
    host.set_echo_reply(ip("10.9.9.9"), Duration::from_millis(1));
    let service = Service::new(host);
    scanner(&service, Request::ScannerStart(settings("10.0.0.0/16")))
        .await
        .unwrap();

    let state = scan(&service, settings("10.9.9.9")).await;

    assert_eq!(state.progress.total, 1);
    assert_eq!(state.devices.len(), 1);
}

#[tokio::test]
async fn this_pc_s_own_address_shows_its_adapter_mac() {
    let host = Arc::new(FakeHost::new());
    host.set_adapters(vec![HostAdapter {
        id: "{L}".into(),
        name: "Ethernet".into(),
        description: String::new(),
        status: LinkStatus::Up,
        speed_bps: None,
        mac: Some("AA-BB-CC-00-11-22".into()),
        dhcp: false,
        addresses: vec![Ipv4Interface {
            address: Ipv4Addr::new(10, 0, 0, 2),
            prefix: 24,
        }],
        gateway: None,
        dns: vec![],
        dns_automatic: false,
    }]);
    host.set_echo_reply(ip("10.0.0.2"), Duration::ZERO);
    let service = Service::new(host);

    let state = scan(&service, settings("10.0.0.2")).await;

    assert_eq!(state.devices[0].mac.as_deref(), Some("AA-BB-CC-00-11-22"));
}

#[tokio::test]
async fn the_last_settings_are_kept_for_next_time() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());
    assert_eq!(
        scanner(&service, Request::ScannerState)
            .await
            .unwrap()
            .settings,
        None
    );

    scan(
        &service,
        ScanSettings {
            ports: vec![443, 22, 443],
            ..settings(" 10.0.0.1 ")
        },
    )
    .await;

    let later = Service::new(host);
    assert_eq!(
        scanner(&later, Request::ScannerState)
            .await
            .unwrap()
            .settings,
        Some(ScanSettings {
            target: "10.0.0.1".into(),
            ports: vec![22, 443],
            concurrency: 64,
        })
    );
}

#[tokio::test]
async fn what_cannot_be_scanned_is_refused() {
    let service = Service::new(Arc::new(FakeHost::new()));

    for (settings, code) in [
        (settings("10.0.0.1, printer"), "invalid_target"),
        (settings(""), "invalid_target"),
        (
            ScanSettings {
                concurrency: 0,
                ..settings("10.0.0.1")
            },
            "invalid_concurrency",
        ),
        (
            ScanSettings {
                ports: vec![0],
                ..settings("10.0.0.1")
            },
            "invalid_ports",
        ),
    ] {
        let error = scanner(&service, Request::ScannerStart(settings))
            .await
            .unwrap_err();
        assert_eq!(error.code, code);
    }
}
