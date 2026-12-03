//! Seam 1: the DHCP Server through the service request interface, against
//! the fake host. Client messages are injected as UDP datagrams; replies are
//! read from what the fake recorded as sent.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use matools_host::adapters::{Adapter as HostAdapter, Ipv4Interface, LinkStatus};
use matools_host::fake::FakeHost;
use matools_host::firewall::RuleProtocol;
use matools_netlogic::dhcp::packet::{BOOT_REQUEST, BROADCAST_FLAG, MessageType, Packet, option};
use matools_protocol::dhcp::{DhcpSettings, DhcpState};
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
    }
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
    let service = Service::new(host.clone());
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

    let restarted = Service::new(host.clone());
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
    let service = Service::new(host.clone());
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
    assert_eq!(added[0].local_address, Some(SERVER));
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
    let service = Service::new(host.clone());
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
    let service = Service::new(host());

    let error = dhcp(&service, Request::DhcpStart).await.unwrap_err();

    assert_eq!(error.code, "no_settings");
}

#[tokio::test]
async fn a_pool_outside_the_interfaces_subnet_is_refused_at_start() {
    let host = host();
    let service = Service::new(host);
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
    let service = Service::new(host());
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
    assert_eq!(last.local_address, Some(SECOND_SERVER));
}

#[tokio::test]
async fn a_port_another_program_holds_is_reported() {
    let host = host();
    host.set_udp_in_use(SocketAddr::from((SERVER, 67)));
    let service = Service::new(host.clone());
    dhcp(&service, Request::DhcpSaveSettings(settings()))
        .await
        .unwrap();

    let error = dhcp(&service, Request::DhcpStart).await.unwrap_err();

    assert_eq!(error.code, "port_in_use");
    assert!(host.recorded_firewall_rule_additions().is_empty());
}
