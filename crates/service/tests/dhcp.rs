//! Seam 1: the DHCP Server through the service request interface, against
//! the fake host. Client messages are injected as UDP datagrams; replies are
//! read from what the fake recorded as sent.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use matools_host::adapters::{Adapter as HostAdapter, Ipv4Interface, LinkStatus};
use matools_host::clock::Clock;
use matools_host::fake::FakeHost;
use matools_host::firewall::RuleProtocol;
use matools_netlogic::dhcp::packet::{BOOT_REQUEST, BROADCAST_FLAG, MessageType, Packet, option};
use matools_protocol::dhcp::{
    DhcpOption, DhcpSettings, DhcpState, LeaseInfo, OptionKind, Reservation,
};
use matools_protocol::service::{Server, ServerChange};
use matools_protocol::{ErrorReply, Event, Reply, Request};
use matools_service::Service;

const LAB: &str = "{22222222-2222-2222-2222-222222222222}";
const OFFICE: &str = "{11111111-1111-1111-1111-111111111111}";
const SECOND_LAB: &str = "{33333333-3333-3333-3333-333333333333}";
const SERVER: Ipv4Addr = Ipv4Addr::new(192, 168, 50, 1);
const SECOND_SERVER: Ipv4Addr = Ipv4Addr::new(10, 9, 0, 1);
const PC: [u8; 6] = [0x3C, 0x7C, 0x3F, 0x11, 0x22, 0x33];
const PRINTER: [u8; 6] = [0x00, 0x1B, 0xA9, 0x4C, 0x5D, 0x6E];

fn adapter(id: &str, name: &str, address: Ipv4Addr, dhcp: bool) -> HostAdapter {
    HostAdapter {
        id: id.into(),
        name: name.into(),
        description: String::new(),
        status: LinkStatus::Up,
        speed_bps: Some(1_000_000_000),
        mac: None,
        dhcp,
        addresses: vec![Ipv4Interface {
            address,
            prefix: 24,
        }],
        gateway: None,
        dns: vec![],
        dns_automatic: dhcp,
    }
}

fn host() -> Arc<FakeHost> {
    let host = Arc::new(FakeHost::new());
    host.set_adapters(vec![
        adapter(OFFICE, "Ethernet", Ipv4Addr::new(192, 168, 1, 23), true),
        adapter(LAB, "Ethernet 2", SERVER, false),
        adapter(SECOND_LAB, "Ethernet 3", SECOND_SERVER, false),
    ]);
    host
}

fn settings() -> DhcpSettings {
    DhcpSettings {
        adapter_id: LAB.into(),
        pool_start: Ipv4Addr::new(192, 168, 50, 100),
        pool_end: Ipv4Addr::new(192, 168, 50, 200),
        prefix: 24,
        lease_seconds: 8 * 3600,
        router: Some(SERVER),
        dns: vec![Ipv4Addr::new(1, 1, 1, 1), Ipv4Addr::new(8, 8, 8, 8)],
        domain: Some("lab.local".into()),
        wins: Some(Ipv4Addr::new(192, 168, 50, 5)),
        options: vec![],
        reservations: vec![],
        reserved_only: false,
        authoritative: false,
    }
}

/// A service whose check for a Foreign DHCP server gives up quickly.
fn new_service(host: Arc<FakeHost>) -> Arc<Service> {
    let service = Service::new(host);
    service.set_dhcp_probe_wait(Duration::from_millis(30));
    service
}

async fn dhcp(service: &Service, request: Request) -> Result<DhcpState, ErrorReply> {
    match service.handle(request).await? {
        Reply::DhcpState(state) => Ok(state),
        other => panic!("expected the DHCP state, got {other:?}"),
    }
}

/// A service with the settings saved and the server started.
async fn running() -> (Arc<FakeHost>, Arc<Service>) {
    let host = host();
    let service = new_service(host.clone());
    dhcp(&service, Request::DhcpSaveSettings(settings()))
        .await
        .unwrap();
    dhcp(&service, Request::DhcpStart).await.unwrap();
    (host, service)
}

fn client(kind: MessageType, mac: [u8; 6], xid: u32, options: Vec<(u8, Vec<u8>)>) -> Packet {
    let mut chaddr = [0u8; 16];
    chaddr[..6].copy_from_slice(&mac);
    let mut all = vec![(option::MESSAGE_TYPE, vec![kind as u8])];
    all.extend(options);
    Packet {
        op: BOOT_REQUEST,
        htype: 1,
        hlen: 6,
        hops: 0,
        xid,
        secs: 0,
        flags: BROADCAST_FLAG,
        ciaddr: Ipv4Addr::UNSPECIFIED,
        yiaddr: Ipv4Addr::UNSPECIFIED,
        siaddr: Ipv4Addr::UNSPECIFIED,
        giaddr: Ipv4Addr::UNSPECIFIED,
        chaddr,
        sname: [0; 64],
        file: [0; 128],
        options: all,
    }
}

fn discover(mac: [u8; 6]) -> Packet {
    client(
        MessageType::Discover,
        mac,
        0xA1,
        vec![(option::HOSTNAME, b"DESKTOP-7QK2".to_vec())],
    )
}

fn request(mac: [u8; 6], address: Ipv4Addr) -> Packet {
    client(
        MessageType::Request,
        mac,
        0xA1,
        vec![
            (option::REQUESTED_ADDRESS, address.octets().to_vec()),
            (option::SERVER_ID, SERVER.octets().to_vec()),
        ],
    )
}

/// Sends a client's broadcast to the server on `server` and returns the
/// server's reply.
async fn exchange_with(host: &FakeHost, server: Ipv4Addr, packet: &Packet) -> (Packet, SocketAddr) {
    let before = host.recorded_udp_sent().len();
    assert!(
        host.deliver_udp(
            SocketAddr::from(([0, 0, 0, 0], 68)),
            SocketAddr::from((server, 67)),
            &packet.encode(),
        ),
        "nothing listens on {server}:67"
    );
    for _ in 0..500 {
        let sent = host.recorded_udp_sent();
        if sent.len() > before {
            let reply = &sent[before];
            assert_eq!(reply.from, SocketAddr::from((server, 67)));
            return (Packet::parse(&reply.data).unwrap(), reply.to);
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    panic!("no reply");
}

async fn exchange(host: &FakeHost, packet: &Packet) -> (Packet, SocketAddr) {
    exchange_with(host, SERVER, packet).await
}

#[tokio::test]
async fn a_discover_gets_an_offer_with_every_configured_option() {
    let (host, _service) = running().await;

    let (offer, to) = exchange(&host, &discover(PC)).await;

    assert_eq!(offer.message_type(), Some(MessageType::Offer));
    assert_eq!(offer.yiaddr, Ipv4Addr::new(192, 168, 50, 100));
    assert_eq!(offer.xid, 0xA1);
    assert_eq!(to, SocketAddr::from(([255, 255, 255, 255], 68)));
    assert_eq!(offer.address_option(option::SERVER_ID), Some(SERVER));
    assert_eq!(
        offer.option(option::SUBNET_MASK),
        Some(&[255, 255, 255, 0][..])
    );
    assert_eq!(offer.option(option::ROUTER), Some(&[192, 168, 50, 1][..]));
    assert_eq!(
        offer.option(option::DNS_SERVERS),
        Some(&[1, 1, 1, 1, 8, 8, 8, 8][..])
    );
    assert_eq!(offer.option(option::DOMAIN_NAME), Some(&b"lab.local"[..]));
    assert_eq!(
        offer.option(option::WINS_SERVERS),
        Some(&[192, 168, 50, 5][..])
    );
    assert_eq!(
        offer.option(option::LEASE_TIME),
        Some(&28_800u32.to_be_bytes()[..])
    );
}

#[tokio::test]
async fn a_request_gets_an_ack_and_the_lease_is_counted() {
    let (host, service) = running().await;
    exchange(&host, &discover(PC)).await;
    let mut events = service.subscribe();

    let (ack, _) = exchange(&host, &request(PC, Ipv4Addr::new(192, 168, 50, 100))).await;

    assert_eq!(ack.message_type(), Some(MessageType::Ack));
    assert_eq!(ack.yiaddr, Ipv4Addr::new(192, 168, 50, 100));
    assert_eq!(ack.option(option::DOMAIN_NAME), Some(&b"lab.local"[..]));
    let changed = tokio::time::timeout(Duration::from_secs(5), events.recv())
        .await
        .unwrap()
        .unwrap();
    let Event::DhcpChanged(state) = changed else {
        panic!("expected dhcp.changed, got {changed:?}");
    };
    assert_eq!(state.active_leases, 1);
    assert_eq!(
        dhcp(&service, Request::DhcpState)
            .await
            .unwrap()
            .active_leases,
        1
    );
}

#[tokio::test]
async fn leases_survive_a_service_restart() {
    let (host, service) = running().await;
    exchange(&host, &discover(PC)).await;
    exchange(&host, &request(PC, Ipv4Addr::new(192, 168, 50, 100))).await;
    dhcp(&service, Request::DhcpStop).await.unwrap();
    drop(service);

    let restarted = new_service(host.clone());
    assert_eq!(
        dhcp(&restarted, Request::DhcpState)
            .await
            .unwrap()
            .active_leases,
        1
    );
    dhcp(&restarted, Request::DhcpStart).await.unwrap();

    let (printer_offer, _) = exchange(&host, &discover(PRINTER)).await;
    let (pc_offer, _) = exchange(&host, &discover(PC)).await;

    assert_eq!(printer_offer.yiaddr, Ipv4Addr::new(192, 168, 50, 101));
    assert_eq!(pc_offer.yiaddr, Ipv4Addr::new(192, 168, 50, 100));
}

#[tokio::test]
async fn starting_and_stopping_manage_the_firewall_rule() {
    let host = host();
    let service = new_service(host.clone());
    dhcp(&service, Request::DhcpSaveSettings(settings()))
        .await
        .unwrap();
    let mut events = service.subscribe();

    let state = dhcp(&service, Request::DhcpStart).await.unwrap();

    assert!(state.running);
    assert_eq!(state.address, Some(SERVER));
    let added = host.recorded_firewall_rule_additions();
    assert_eq!(added.len(), 1);
    assert_eq!(added[0].name, "MaTools – DHCP Server");
    assert_eq!(added[0].protocol, RuleProtocol::Udp(67));
    assert_eq!(added[0].interface.as_deref(), Some("Ethernet 2"));
    assert!(host.udp_bound(SocketAddr::from((SERVER, 67))));
    assert_eq!(
        events.try_recv().unwrap(),
        Event::ServerChanged(ServerChange {
            server: Server::Dhcp,
            running: true
        })
    );

    let state = dhcp(&service, Request::DhcpStop).await.unwrap();

    assert!(!state.running);
    assert!(
        !host
            .firewall_rules()
            .contains(&"MaTools – DHCP Server".to_string())
    );
    assert!(!host.udp_bound(SocketAddr::from((SERVER, 67))));
}

#[tokio::test]
async fn will_not_serve_on_an_interface_that_uses_dhcp_itself() {
    let host = host();
    let service = new_service(host.clone());
    let on_office = DhcpSettings {
        adapter_id: OFFICE.into(),
        pool_start: Ipv4Addr::new(192, 168, 1, 100),
        pool_end: Ipv4Addr::new(192, 168, 1, 200),
        router: None,
        ..settings()
    };
    dhcp(&service, Request::DhcpSaveSettings(on_office))
        .await
        .unwrap();

    let error = dhcp(&service, Request::DhcpStart).await.unwrap_err();

    assert_eq!(error.code, "interface_uses_dhcp");
    assert!(host.recorded_firewall_rule_additions().is_empty());
}

#[tokio::test]
async fn needs_saved_settings_to_start() {
    let service = new_service(host());

    let error = dhcp(&service, Request::DhcpStart).await.unwrap_err();

    assert_eq!(error.code, "no_settings");
}

#[tokio::test]
async fn a_pool_outside_the_interfaces_subnet_is_refused_at_start() {
    let host = host();
    let service = new_service(host);
    let elsewhere = DhcpSettings {
        pool_start: Ipv4Addr::new(10, 1, 1, 100),
        pool_end: Ipv4Addr::new(10, 1, 1, 200),
        router: None,
        ..settings()
    };
    dhcp(&service, Request::DhcpSaveSettings(elsewhere))
        .await
        .unwrap();

    let error = dhcp(&service, Request::DhcpStart).await.unwrap_err();

    assert_eq!(error.code, "pool_outside_interface");
}

#[tokio::test]
async fn settings_that_cannot_work_are_refused() {
    let service = new_service(host());
    let backwards = DhcpSettings {
        pool_start: Ipv4Addr::new(192, 168, 50, 200),
        pool_end: Ipv4Addr::new(192, 168, 50, 100),
        ..settings()
    };

    let error = dhcp(&service, Request::DhcpSaveSettings(backwards))
        .await
        .unwrap_err();

    assert_eq!(error.code, "invalid_settings");
    assert_eq!(
        dhcp(&service, Request::DhcpState).await.unwrap().settings,
        None
    );
}

#[tokio::test]
async fn saving_while_running_reloads_without_a_restart() {
    let (host, service) = running().await;
    let changed = DhcpSettings {
        dns: vec![Ipv4Addr::new(9, 9, 9, 9)],
        domain: Some("  ".into()),
        ..settings()
    };

    let state = dhcp(&service, Request::DhcpSaveSettings(changed))
        .await
        .unwrap();
    let (offer, _) = exchange(&host, &discover(PC)).await;

    assert!(state.running);
    assert_eq!(state.settings.unwrap().domain, None, "blank means none");
    assert_eq!(offer.option(option::DNS_SERVERS), Some(&[9, 9, 9, 9][..]));
    assert_eq!(offer.option(option::DOMAIN_NAME), None);
    assert_eq!(host.recorded_firewall_rule_additions().len(), 1);
}

#[tokio::test]
async fn saving_another_interface_while_running_moves_the_server() {
    let (host, service) = running().await;
    let moved = DhcpSettings {
        adapter_id: SECOND_LAB.into(),
        pool_start: Ipv4Addr::new(10, 9, 0, 50),
        pool_end: Ipv4Addr::new(10, 9, 0, 60),
        router: None,
        ..settings()
    };

    let state = dhcp(&service, Request::DhcpSaveSettings(moved))
        .await
        .unwrap();
    let (offer, _) = exchange_with(&host, SECOND_SERVER, &discover(PC)).await;

    assert_eq!(state.address, Some(SECOND_SERVER));
    assert!(!host.udp_bound(SocketAddr::from((SERVER, 67))));
    assert_eq!(offer.yiaddr, Ipv4Addr::new(10, 9, 0, 50));
    let last = host.recorded_firewall_rule_additions().pop().unwrap();
    assert_eq!(last.interface.as_deref(), Some("Ethernet 3"));
}

#[tokio::test]
async fn a_port_another_program_holds_is_reported() {
    let host = host();
    host.set_udp_in_use(SocketAddr::from((SERVER, 67)));
    let service = new_service(host.clone());
    dhcp(&service, Request::DhcpSaveSettings(settings()))
        .await
        .unwrap();

    let error = dhcp(&service, Request::DhcpStart).await.unwrap_err();

    assert_eq!(error.code, "port_in_use");
    assert!(host.recorded_firewall_rule_additions().is_empty());
}

const FOREIGN: Ipv4Addr = Ipv4Addr::new(192, 168, 50, 254);

/// Waits for the check's DISCOVER, broadcast from the interface's client
/// port, and returns it.
async fn probe_discover(host: &FakeHost) -> Packet {
    for _ in 0..200 {
        let sent = host.recorded_udp_sent();
        if let Some(datagram) = sent
            .iter()
            .find(|d| d.from == SocketAddr::from((SERVER, 68)))
        {
            assert_eq!(datagram.to, SocketAddr::from(([255, 255, 255, 255], 67)));
            return Packet::parse(&datagram.data).unwrap();
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("no DISCOVER was broadcast");
}

/// The OFFER a Foreign DHCP server sends in answer to `discover`.
fn foreign_offer(discover: &Packet) -> Packet {
    let mut offer = discover.clone();
    offer.op = 2;
    offer.yiaddr = Ipv4Addr::new(192, 168, 50, 31);
    offer.options = vec![
        (option::MESSAGE_TYPE, vec![MessageType::Offer as u8]),
        (option::SERVER_ID, FOREIGN.octets().to_vec()),
    ];
    offer
}

/// A service with the settings saved, waiting long enough for a test to
/// answer its check.
async fn saved_with_patient_check() -> (Arc<FakeHost>, Arc<Service>) {
    let host = host();
    let service = new_service(host.clone());
    service.set_dhcp_probe_wait(Duration::from_secs(10));
    dhcp(&service, Request::DhcpSaveSettings(settings()))
        .await
        .unwrap();
    (host, service)
}

#[tokio::test]
async fn a_foreign_offer_during_the_check_blocks_the_start_and_names_the_server() {
    let (host, service) = saved_with_patient_check().await;
    let mut events = service.subscribe();

    let starting = tokio::spawn({
        let service = service.clone();
        async move { dhcp(&service, Request::DhcpStart).await }
    });
    let discover = probe_discover(&host).await;
    assert_eq!(discover.message_type(), Some(MessageType::Discover));
    assert!(host.deliver_udp(
        SocketAddr::from((FOREIGN, 67)),
        SocketAddr::from((SERVER, 68)),
        &foreign_offer(&discover).encode(),
    ));
    let state = starting.await.unwrap().unwrap();

    assert!(!state.running);
    assert_eq!(state.foreign_server, Some(FOREIGN));
    assert!(!host.udp_bound(SocketAddr::from((SERVER, 67))));
    assert!(!host.udp_bound(SocketAddr::from((SERVER, 68))));
    assert!(host.firewall_rules().is_empty());
    let mut saw_event = false;
    while let Ok(event) = events.try_recv() {
        if let Event::DhcpChanged(changed) = event {
            saw_event |= changed.foreign_server == Some(FOREIGN);
        }
    }
    assert!(saw_event, "the widget hears what the check found");
}

#[tokio::test]
async fn start_anyway_serves_despite_a_foreign_server() {
    let (host, service) = saved_with_patient_check().await;
    let starting = tokio::spawn({
        let service = service.clone();
        async move { dhcp(&service, Request::DhcpStart).await }
    });
    let check = probe_discover(&host).await;
    host.deliver_udp(
        SocketAddr::from((FOREIGN, 67)),
        SocketAddr::from((SERVER, 68)),
        &foreign_offer(&check).encode(),
    );
    starting.await.unwrap().unwrap();
    let checks = host.recorded_udp_sent().len();

    let state = dhcp(&service, Request::DhcpStartAnyway).await.unwrap();

    assert!(state.running);
    assert_eq!(state.foreign_server, None);
    assert_eq!(host.recorded_udp_sent().len(), checks, "no second check");
    let (offer, _) = exchange(&host, &discover(PC)).await;
    assert_eq!(offer.message_type(), Some(MessageType::Offer));
}

#[tokio::test]
async fn with_no_foreign_answer_the_server_starts_directly() {
    let (host, service) = running().await;

    let discover = probe_discover(&host).await;

    assert_eq!(discover.mac(), "02-4D-41-54-4F-4C");
    assert!(dhcp(&service, Request::DhcpState).await.unwrap().running);
}

#[tokio::test]
async fn our_own_answer_is_not_a_foreign_server() {
    let (host, service) = saved_with_patient_check().await;
    service.set_dhcp_probe_wait(Duration::from_millis(200));
    let starting = tokio::spawn({
        let service = service.clone();
        async move { dhcp(&service, Request::DhcpStart).await }
    });
    let discover = probe_discover(&host).await;
    let mut own = foreign_offer(&discover);
    own.options[1] = (option::SERVER_ID, SERVER.octets().to_vec());
    host.deliver_udp(
        SocketAddr::from((SERVER, 67)),
        SocketAddr::from((SERVER, 68)),
        &own.encode(),
    );

    let state = starting.await.unwrap().unwrap();

    assert!(state.running);
    assert_eq!(state.foreign_server, None);
}

#[tokio::test]
async fn when_the_client_port_is_taken_the_check_is_skipped() {
    let host = host();
    host.set_udp_in_use(SocketAddr::from((SERVER, 68)));
    let service = new_service(host.clone());
    dhcp(&service, Request::DhcpSaveSettings(settings()))
        .await
        .unwrap();

    let state = dhcp(&service, Request::DhcpStart).await.unwrap();

    assert!(state.running);
}

fn added(code: u8, kind: OptionKind, value: &str) -> DhcpOption {
    DhcpOption {
        code,
        kind,
        value: value.into(),
    }
}

#[tokio::test]
async fn added_options_are_sent_in_the_offer_and_the_ack() {
    let host = host();
    let service = new_service(host.clone());
    let with_options = DhcpSettings {
        options: vec![
            added(66, OptionKind::Text, "192.168.50.1"),
            added(67, OptionKind::Text, "pxelinux.0"),
            added(42, OptionKind::Addresses, "192.168.50.1, 192.168.50.2"),
            added(119, OptionKind::Domains, "lab.local"),
            added(121, OptionKind::Routes, "10.17.0.0/16 192.168.50.254"),
            added(43, OptionKind::Hex, "01 04 c0 a8 32 01"),
        ],
        ..settings()
    };
    dhcp(&service, Request::DhcpSaveSettings(with_options))
        .await
        .unwrap();
    dhcp(&service, Request::DhcpStart).await.unwrap();

    let (offer, _) = exchange(&host, &discover(PC)).await;
    let (ack, _) = exchange(&host, &request(PC, offer.yiaddr)).await;

    for reply in [&offer, &ack] {
        assert_eq!(reply.option(66), Some(&b"192.168.50.1"[..]));
        assert_eq!(reply.option(67), Some(&b"pxelinux.0"[..]));
        assert_eq!(
            reply.option(42),
            Some(&[192, 168, 50, 1, 192, 168, 50, 2][..])
        );
        assert_eq!(reply.option(119), Some(&b"lablocal "[..]));
        assert_eq!(
            reply.option(121),
            Some(&[16, 10, 17, 192, 168, 50, 254][..])
        );
        assert_eq!(reply.option(43), Some(&[1, 4, 192, 168, 50, 1][..]));
    }
    assert_eq!(ack.message_type(), Some(MessageType::Ack));
}

#[tokio::test]
async fn options_are_kept_with_the_settings() {
    let host = host();
    let service = new_service(host.clone());
    let with_option = DhcpSettings {
        options: vec![added(150, OptionKind::Addresses, "192.168.50.1")],
        ..settings()
    };
    dhcp(&service, Request::DhcpSaveSettings(with_option.clone()))
        .await
        .unwrap();

    let restarted = new_service(host);
    let state = dhcp(&restarted, Request::DhcpState).await.unwrap();

    assert_eq!(state.settings, Some(with_option));
}

#[tokio::test]
async fn options_that_cannot_be_sent_are_refused() {
    let service = new_service(host());
    for options in [
        vec![added(3, OptionKind::Addresses, "192.168.50.1")],
        vec![added(53, OptionKind::Hex, "01")],
        vec![added(42, OptionKind::Text, "not addresses")],
        vec![added(42, OptionKind::Addresses, "192.168.50")],
        vec![added(200, OptionKind::Hex, "zz")],
        vec![added(200, OptionKind::Text, "  ")],
        vec![
            added(66, OptionKind::Text, "a"),
            added(66, OptionKind::Text, "b"),
        ],
    ] {
        let refused = dhcp(
            &service,
            Request::DhcpSaveSettings(DhcpSettings {
                options: options.clone(),
                ..settings()
            }),
        )
        .await
        .unwrap_err();

        assert_eq!(refused.code, "invalid_settings", "{options:?}");
    }
}

/// Delivers a client's message and returns the reply, or `None` if the
/// server stays silent.
async fn try_exchange(host: &FakeHost, packet: &Packet) -> Option<Packet> {
    let before = host.recorded_udp_sent().len();
    assert!(host.deliver_udp(
        SocketAddr::from(([0, 0, 0, 0], 68)),
        SocketAddr::from((SERVER, 67)),
        &packet.encode(),
    ));
    for _ in 0..100 {
        let sent = host.recorded_udp_sent();
        if sent.len() > before {
            return Some(Packet::parse(&sent[before].data).unwrap());
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    None
}

async fn started_with(settings: DhcpSettings) -> (Arc<FakeHost>, Arc<Service>) {
    let host = host();
    let service = new_service(host.clone());
    dhcp(&service, Request::DhcpSaveSettings(settings))
        .await
        .unwrap();
    dhcp(&service, Request::DhcpStart).await.unwrap();
    (host, service)
}

async fn leases(service: &Service) -> Vec<LeaseInfo> {
    match service.handle(Request::DhcpLeases).await.unwrap() {
        Reply::DhcpLeases(reply) => reply.leases,
        other => panic!("expected the leases, got {other:?}"),
    }
}

fn reserve(mac: &str, address: Ipv4Addr) -> Reservation {
    Reservation {
        mac: mac.into(),
        address,
        name: None,
    }
}

const PINNED: Ipv4Addr = Ipv4Addr::new(192, 168, 50, 20);

#[tokio::test]
async fn the_leases_tab_lists_clients_with_their_address_and_when_it_runs_out() {
    let (host, service) = running().await;
    assert!(leases(&service).await.is_empty());

    let (offer, _) = exchange(&host, &discover(PC)).await;
    exchange(&host, &request(PC, offer.yiaddr)).await;

    let expires_at = (host.now() + Duration::from_secs(8 * 3600))
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        * 1000;
    assert_eq!(
        leases(&service).await,
        vec![LeaseInfo {
            mac: "3C-7C-3F-11-22-33".into(),
            address: Ipv4Addr::new(192, 168, 50, 100),
            hostname: Some("DESKTOP-7QK2".into()),
            expires_at,
            reserved: false,
        }]
    );
}

#[tokio::test]
async fn a_reservation_pins_the_address_for_that_device_across_restarts() {
    let pinned = DhcpSettings {
        reservations: vec![reserve("3c:7c:3f:11:22:33", PINNED)],
        ..settings()
    };
    let (host, service) = started_with(pinned).await;

    let saved = dhcp(&service, Request::DhcpState).await.unwrap();
    assert_eq!(
        saved.settings.unwrap().reservations[0].mac,
        "3C-7C-3F-11-22-33"
    );
    let (offer, _) = exchange(&host, &discover(PC)).await;
    exchange(&host, &request(PC, offer.yiaddr)).await;
    assert_eq!(offer.yiaddr, PINNED);
    assert!(leases(&service).await[0].reserved);

    dhcp(&service, Request::DhcpStop).await.unwrap();
    drop(service);
    let restarted = new_service(host.clone());
    dhcp(&restarted, Request::DhcpStart).await.unwrap();
    let (again, _) = exchange(&host, &discover(PC)).await;

    assert_eq!(again.yiaddr, PINNED);
}

#[tokio::test]
async fn reserved_only_mode_ignores_unknown_clients() {
    let (host, _service) = started_with(DhcpSettings {
        reservations: vec![reserve("00-1B-A9-4C-5D-6E", PINNED)],
        reserved_only: true,
        ..settings()
    })
    .await;

    assert_eq!(try_exchange(&host, &discover(PC)).await, None);
    let printer = try_exchange(&host, &discover(PRINTER)).await.unwrap();
    assert_eq!(printer.yiaddr, PINNED);
}

#[tokio::test]
async fn authoritative_mode_refuses_unknown_or_wrong_requests() {
    let unknown = client(
        MessageType::Request,
        PC,
        0xB2,
        vec![(option::REQUESTED_ADDRESS, vec![192, 168, 50, 150])],
    );
    let wrong = client(
        MessageType::Request,
        PRINTER,
        0xB3,
        vec![(option::REQUESTED_ADDRESS, vec![10, 9, 9, 9])],
    );

    let (quiet_host, _quiet) = started_with(settings()).await;
    assert_eq!(try_exchange(&quiet_host, &unknown).await, None);
    assert_eq!(try_exchange(&quiet_host, &wrong).await, None);

    let (host, _service) = started_with(DhcpSettings {
        authoritative: true,
        ..settings()
    })
    .await;
    for refused in [&unknown, &wrong] {
        let nak = try_exchange(&host, refused).await.unwrap();
        assert_eq!(nak.message_type(), Some(MessageType::Nak));
    }
}

#[tokio::test]
async fn reservations_that_cannot_work_are_refused() {
    let service = new_service(host());
    for reservations in [
        vec![reserve("not a mac", PINNED)],
        vec![reserve("3C-7C-3F-11-22-33", Ipv4Addr::new(10, 0, 0, 5))],
        vec![reserve(
            "3C-7C-3F-11-22-33",
            Ipv4Addr::new(192, 168, 50, 255),
        )],
        vec![
            reserve("3C-7C-3F-11-22-33", PINNED),
            reserve("3c-7c-3f-11-22-33", Ipv4Addr::new(192, 168, 50, 21)),
        ],
        vec![
            reserve("3C-7C-3F-11-22-33", PINNED),
            reserve("00-1B-A9-4C-5D-6E", PINNED),
        ],
    ] {
        let refused = dhcp(
            &service,
            Request::DhcpSaveSettings(DhcpSettings {
                reservations: reservations.clone(),
                ..settings()
            }),
        )
        .await
        .unwrap_err();

        assert_eq!(refused.code, "invalid_settings", "{reservations:?}");
    }
}

#[tokio::test]
async fn the_state_names_the_last_client_given_an_address() {
    let (host, service) = running().await;
    assert_eq!(
        dhcp(&service, Request::DhcpState)
            .await
            .unwrap()
            .last_client,
        None
    );
    let mut events = service.subscribe();

    for mac in [PC, PRINTER] {
        let (offer, _) = exchange(&host, &discover(mac)).await;
        exchange(&host, &request(mac, offer.yiaddr)).await;
    }

    let last = dhcp(&service, Request::DhcpState)
        .await
        .unwrap()
        .last_client
        .unwrap();
    assert_eq!(last.mac, "00-1B-A9-4C-5D-6E");
    assert_eq!(last.address, Ipv4Addr::new(192, 168, 50, 101));
    let mut announced = None;
    while let Ok(event) = events.try_recv() {
        if let Event::DhcpChanged(state) = event {
            announced = state.last_client;
        }
    }
    assert_eq!(announced, Some(last));
}
