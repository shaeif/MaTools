//! Seam 1: Neighbor Discovery through the service request interface, with
//! recorded frames arriving through the fake host's link (and MNDP datagrams
//! through its sockets).

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use matools_host::adapters::{Adapter as HostAdapter, Ipv4Interface, LinkStatus};
use matools_host::fake::FakeHost;
use matools_host::firewall::RuleProtocol;
use matools_netlogic::neighbors as neighbors_logic;
use matools_protocol::neighbors::{
    AnnounceRequest, NeighborsState, Protocol, ProtocolsRequest, StartRequest,
};
use matools_protocol::service::Server;
use matools_protocol::{ErrorReply, Event, Reply, Request};
use matools_service::Service;

const LAB: &str = "{22222222-2222-2222-2222-222222222222}";
const LLDP: &str = include_str!("../../netlogic/src/neighbors/fixtures/lldp-cisco-2960x.hex");
const CDP: &str = include_str!("../../netlogic/src/neighbors/fixtures/cdp-cisco-2960x.hex");
const PHONE: &str = include_str!("../../netlogic/src/neighbors/fixtures/cdp-ip-phone.hex");
const EDP: &str = include_str!("../../netlogic/src/neighbors/fixtures/edp-x460.hex");
const FDP: &str = include_str!("../../netlogic/src/neighbors/fixtures/fdp-icx7150.hex");
const SONMP: &str = include_str!("../../netlogic/src/neighbors/fixtures/sonmp-vsp.hex");
const MNDP: &str = include_str!("../../netlogic/src/neighbors/fixtures/mndp-rb4011.hex");

/// Where MNDP is heard: UDP 5678 on the adapter's address.
fn mndp_socket() -> SocketAddr {
    SocketAddr::from((Ipv4Addr::new(192, 168, 50, 23), 5678))
}

fn mikrotik() -> SocketAddr {
    SocketAddr::from((Ipv4Addr::new(192, 168, 50, 1), 5678))
}

fn frame(hex: &str) -> Vec<u8> {
    let hex: String = hex.split_whitespace().collect();
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn host() -> Arc<FakeHost> {
    let host = Arc::new(FakeHost::new());
    host.set_adapters(vec![HostAdapter {
        id: LAB.into(),
        name: "Ethernet".into(),
        description: "Intel(R) Ethernet Connection I219-V".into(),
        status: LinkStatus::Up,
        speed_bps: Some(1_000_000_000),
        mac: Some("3C-7C-3F-11-22-33".into()),
        dhcp: true,
        addresses: vec![Ipv4Interface {
            address: Ipv4Addr::new(192, 168, 50, 23),
            prefix: 24,
        }],
        gateway: None,
        dns: vec![],
        dns_automatic: true,
    }]);
    host
}

async fn neighbors(service: &Service, request: Request) -> Result<NeighborsState, ErrorReply> {
    match service.handle(request).await? {
        Reply::NeighborsState(state) => Ok(state),
        other => panic!("expected the neighbors state, got {other:?}"),
    }
}

fn start() -> Request {
    Request::NeighborsStart(StartRequest {
        adapter_id: LAB.into(),
    })
}

/// The next neighbors change.
async fn changed(events: &mut tokio::sync::broadcast::Receiver<Event>) -> NeighborsState {
    loop {
        if let Event::NeighborsChanged(state) = events.recv().await.unwrap() {
            return state;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_recorded_lldp_frame_gives_a_neighbor_with_its_port_and_vlan() {
    let host = host();
    let service = Service::new(host.clone());
    let started = neighbors(&service, start()).await.unwrap();
    assert!(started.listening);
    assert_eq!(host.capturing(), [LAB]);
    let mut events = service.subscribe();

    host.receive_frame(LAB, &frame(LLDP));

    let state = changed(&mut events).await;
    let switch = &state.neighbors[0];
    assert_eq!(switch.name.as_deref(), Some("core-sw-01"));
    assert_eq!(switch.port.as_deref(), Some("Gi1/0/12"));
    assert_eq!(switch.native_vlan, Some(50));
    assert_eq!(switch.voice_vlan, Some(150));
    assert_eq!(
        switch.management,
        [IpAddr::V4(Ipv4Addr::new(192, 168, 50, 2))]
    );
    assert_eq!(switch.protocols, [Protocol::Lldp]);
    assert_eq!(switch.mac, "00:1b:54:aa:bb:8c");
}

#[tokio::test(start_paused = true)]
async fn a_neighbor_heard_by_lldp_and_cdp_appears_once() {
    let host = host();
    let service = Service::new(host.clone());
    neighbors(&service, start()).await.unwrap();
    let mut events = service.subscribe();

    host.receive_frame(LAB, &frame(LLDP));
    host.receive_frame(LAB, &frame(CDP));
    changed(&mut events).await;
    let state = changed(&mut events).await;

    assert_eq!(state.neighbors.len(), 1);
    assert_eq!(
        state.neighbors[0].protocols,
        [Protocol::Lldp, Protocol::Cdp]
    );
    assert_eq!(
        state.neighbors[0].platform.as_deref(),
        Some("WS-C2960X-48FPD-L")
    );
}

#[tokio::test(start_paused = true)]
async fn neighbors_expire_after_their_time_to_live() {
    let host = host();
    let service = Service::new(host.clone());
    neighbors(&service, start()).await.unwrap();
    let mut events = service.subscribe();
    host.receive_frame(LAB, &frame(LLDP));
    host.receive_frame(LAB, &frame(PHONE));
    changed(&mut events).await;
    changed(&mut events).await;

    host.advance(Duration::from_secs(121));
    let after_lldp = changed(&mut events).await;
    host.advance(Duration::from_secs(60));
    let after_cdp = changed(&mut events).await;

    let names: Vec<_> = after_lldp
        .neighbors
        .iter()
        .map(|n| n.name.clone().unwrap())
        .collect();
    assert_eq!(names, ["SEP001122334455"], "the switch's 120 s are over");
    assert!(after_cdp.neighbors.is_empty(), "the phone's 180 s too");
}

#[tokio::test(start_paused = true)]
async fn protocols_turned_off_are_not_listened_to() {
    let host = host();
    let service = Service::new(host.clone());
    neighbors(&service, start()).await.unwrap();
    let mut events = service.subscribe();
    host.receive_frame(LAB, &frame(LLDP));
    host.receive_frame(LAB, &frame(CDP));
    changed(&mut events).await;
    changed(&mut events).await;

    let state = neighbors(
        &service,
        Request::NeighborsSetProtocols(ProtocolsRequest {
            protocols: vec![Protocol::Lldp],
        }),
    )
    .await
    .unwrap();
    host.receive_frame(LAB, &frame(PHONE));
    tokio::time::sleep(Duration::from_millis(10)).await;

    assert_eq!(state.protocols, [Protocol::Lldp]);
    assert_eq!(state.neighbors[0].protocols, [Protocol::Lldp]);
    let now = neighbors(&service, Request::NeighborsState).await.unwrap();
    assert_eq!(now.neighbors.len(), 1, "the phone only speaks CDP");
}

#[tokio::test(start_paused = true)]
async fn edp_fdp_and_sonmp_neighbors_are_shown_when_their_protocols_are_on() {
    let host = host();
    let service = Service::new(host.clone());
    let started = neighbors(&service, start()).await.unwrap();
    assert_eq!(
        started.protocols,
        [
            Protocol::Lldp,
            Protocol::Cdp,
            Protocol::Mndp,
            Protocol::Sonmp
        ],
        "EDP and FDP start off"
    );
    let mut events = service.subscribe();

    host.receive_frame(LAB, &frame(EDP));
    host.receive_frame(LAB, &frame(FDP));
    host.receive_frame(LAB, &frame(SONMP));
    let sonmp_only = changed(&mut events).await;
    assert_eq!(sonmp_only.neighbors.len(), 1);
    assert_eq!(sonmp_only.neighbors[0].protocols, [Protocol::Sonmp]);
    assert_eq!(sonmp_only.neighbors[0].port.as_deref(), Some("1/7"));

    neighbors(
        &service,
        Request::NeighborsSetProtocols(ProtocolsRequest {
            protocols: vec![Protocol::Edp, Protocol::Fdp, Protocol::Sonmp],
        }),
    )
    .await
    .unwrap();
    changed(&mut events).await;
    host.receive_frame(LAB, &frame(EDP));
    host.receive_frame(LAB, &frame(FDP));
    changed(&mut events).await;
    let all = changed(&mut events).await;

    let names: Vec<_> = all.neighbors.iter().map(|n| n.name.clone()).collect();
    assert_eq!(
        names,
        [None, Some("x460-core".into()), Some("icx7150-lab".into())]
    );
}

#[tokio::test(start_paused = true)]
async fn stopping_ends_the_capture_and_the_server() {
    let host = host();
    let service = Service::new(host.clone());
    neighbors(&service, start()).await.unwrap();
    let mut events = service.subscribe();
    host.receive_frame(LAB, &frame(LLDP));
    changed(&mut events).await;

    let stopped = neighbors(&service, Request::NeighborsStop).await.unwrap();

    assert!(!stopped.listening);
    assert_eq!(stopped.neighbors.len(), 1, "kept until it expires");
    assert!(host.capturing().is_empty());
    let Reply::RunningServers(running) = service.handle(Request::RunningServers).await.unwrap()
    else {
        panic!()
    };
    assert!(!running.running.contains(&Server::Neighbors));
}

#[tokio::test(start_paused = true)]
async fn a_capture_that_ends_says_so() {
    let host = host();
    let service = Service::new(host.clone());
    neighbors(&service, start()).await.unwrap();
    let mut events = service.subscribe();

    host.end_captures();

    let state = changed(&mut events).await;
    assert!(!state.listening);
    assert!(state.error.is_some());
}

#[tokio::test(start_paused = true)]
async fn without_npcap_it_explains_and_listens_for_mndp_only() {
    let host = host();
    host.set_npcap_installed(false);
    let service = Service::new(host.clone());

    let state = neighbors(&service, Request::NeighborsState).await.unwrap();
    let started = neighbors(&service, start()).await.unwrap();

    assert!(!state.npcap);
    assert!(started.listening);
    assert!(host.capturing().is_empty());
    assert!(host.udp_bound(mndp_socket()));
    assert!(matches!(
        service.handle(Request::IpConfigAdapters).await,
        Ok(Reply::IpConfigAdapters(_))
    ));
}

#[tokio::test(start_paused = true)]
async fn a_mikrotik_announcing_by_mndp_is_shown_without_npcap() {
    let host = host();
    host.set_npcap_installed(false);
    let service = Service::new(host.clone());
    neighbors(&service, start()).await.unwrap();
    let mut events = service.subscribe();

    assert!(host.deliver_udp(mikrotik(), mndp_socket(), &frame(MNDP)));

    let state = changed(&mut events).await;
    let router = &state.neighbors[0];
    assert_eq!(router.name.as_deref(), Some("gw-mikrotik"));
    assert_eq!(router.port.as_deref(), Some("ether2"));
    assert_eq!(router.platform.as_deref(), Some("MikroTik RB4011iGS+"));
    assert_eq!(router.protocols, [Protocol::Mndp]);
    assert_eq!(router.mac, "48:a9:8a:12:34:57");
}

#[tokio::test(start_paused = true)]
async fn mndp_is_let_in_through_the_firewall_on_the_adapter_only_while_listening() {
    let host = host();
    let service = Service::new(host.clone());
    neighbors(&service, start()).await.unwrap();

    let rule = host.recorded_firewall_rule_additions().pop().unwrap();
    assert_eq!(rule.name, "MaTools – Neighbor Discovery");
    assert_eq!(rule.protocol, RuleProtocol::Udp(5678));
    assert_eq!(rule.local_address, Some(Ipv4Addr::new(192, 168, 50, 23)));

    neighbors(&service, Request::NeighborsStop).await.unwrap();

    assert!(!host.udp_bound(mndp_socket()));
    assert!(
        !host
            .firewall_rules()
            .contains(&"MaTools – Neighbor Discovery".to_string())
    );
}

#[tokio::test(start_paused = true)]
async fn mndp_turned_off_is_not_listened_to() {
    let host = host();
    let service = Service::new(host.clone());
    neighbors(&service, start()).await.unwrap();
    neighbors(
        &service,
        Request::NeighborsSetProtocols(ProtocolsRequest {
            protocols: vec![Protocol::Lldp],
        }),
    )
    .await
    .unwrap();
    let mut events = service.subscribe();

    host.deliver_udp(mikrotik(), mndp_socket(), &frame(MNDP));
    host.receive_frame(LAB, &frame(LLDP));

    let state = changed(&mut events).await;
    assert_eq!(state.neighbors.len(), 1);
    assert_eq!(state.neighbors[0].protocols, [Protocol::Lldp]);
}

#[tokio::test(start_paused = true)]
async fn when_another_program_has_the_mndp_port_npcap_protocols_still_work() {
    let host = host();
    host.set_udp_in_use(mndp_socket());
    let service = Service::new(host.clone());

    let started = neighbors(&service, start()).await.unwrap();

    assert!(started.listening);
    assert!(started.error.unwrap().contains("5678"));
    let mut events = service.subscribe();
    host.receive_frame(LAB, &frame(LLDP));
    assert_eq!(changed(&mut events).await.neighbors.len(), 1);
}

#[tokio::test(start_paused = true)]
async fn without_npcap_or_the_mndp_port_there_is_nothing_to_listen_with() {
    let host = host();
    host.set_npcap_installed(false);
    host.set_udp_in_use(mndp_socket());
    let service = Service::new(host.clone());

    let refused = neighbors(&service, start()).await.unwrap_err();

    assert_eq!(refused.code, "mndp_port_in_use");
    assert!(
        !neighbors(&service, Request::NeighborsState)
            .await
            .unwrap()
            .listening
    );
}

#[tokio::test]
async fn the_adapter_and_protocols_are_remembered() {
    let host = host();
    let service = Service::new(host.clone());
    neighbors(&service, start()).await.unwrap();
    neighbors(
        &service,
        Request::NeighborsSetProtocols(ProtocolsRequest {
            protocols: vec![Protocol::Cdp, Protocol::Lldp],
        }),
    )
    .await
    .unwrap();

    let restarted = Service::new(host);
    let state = neighbors(&restarted, Request::NeighborsState)
        .await
        .unwrap();

    assert_eq!(state.adapter_id.as_deref(), Some(LAB));
    assert_eq!(state.protocols, [Protocol::Lldp, Protocol::Cdp]);
    assert!(!state.listening);
}

#[tokio::test]
async fn an_unknown_adapter_is_refused() {
    let service = Service::new(host());

    let refused = neighbors(
        &service,
        Request::NeighborsStart(StartRequest {
            adapter_id: "{nope}".into(),
        }),
    )
    .await
    .unwrap_err();

    assert_eq!(refused.code, "adapter_not_found");
}

fn announce(on: bool) -> Request {
    Request::NeighborsSetAnnounce(AnnounceRequest { on })
}

/// The LLDP frames this PC sent, decoded.
fn announced(host: &FakeHost) -> Vec<neighbors_logic::Announcement> {
    host.sent_frames()
        .into_iter()
        .map(|(adapter, frame)| {
            assert_eq!(adapter, LAB);
            neighbors_logic::decode(&frame).expect("an LLDP frame")
        })
        .collect()
}

#[tokio::test(start_paused = true)]
async fn announcing_sends_this_pc_by_lldp_every_30_seconds_while_listening() {
    let host = host();
    let service = Service::new(host.clone());
    let on = neighbors(&service, announce(true)).await.unwrap();
    assert!(on.announce);
    assert!(host.sent_frames().is_empty(), "not listening yet");

    neighbors(&service, start()).await.unwrap();
    tokio::time::sleep(Duration::from_secs(61)).await;

    let frames = announced(&host);
    assert_eq!(frames.len(), 3, "at once, then at 30 and 60 s");
    let pc = &frames[0];
    assert_eq!(pc.name.as_deref(), Some("LAB-PC"));
    assert_eq!(pc.port_description.as_deref(), Some("Ethernet"));
    assert_eq!(pc.source, [0x3c, 0x7c, 0x3f, 0x11, 0x22, 0x33]);
    assert_eq!(pc.management, [IpAddr::V4(Ipv4Addr::new(192, 168, 50, 23))]);
    assert_eq!(pc.ttl, 120);
}

#[tokio::test(start_paused = true)]
async fn turning_announcing_on_while_listening_announces_at_once() {
    let host = host();
    let service = Service::new(host.clone());
    neighbors(&service, start()).await.unwrap();
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(host.sent_frames().is_empty(), "off by default");

    neighbors(&service, announce(true)).await.unwrap();

    assert_eq!(announced(&host).len(), 1);
}

#[tokio::test(start_paused = true)]
async fn turning_announcing_off_or_stopping_tells_the_switch_to_forget_this_pc() {
    let host = host();
    let service = Service::new(host.clone());
    neighbors(&service, announce(true)).await.unwrap();
    neighbors(&service, start()).await.unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;

    neighbors(&service, announce(false)).await.unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;

    let ttls: Vec<u16> = announced(&host).iter().map(|a| a.ttl).collect();
    assert_eq!(ttls, [120, 0], "nothing more once off");

    neighbors(&service, announce(true)).await.unwrap();
    neighbors(&service, Request::NeighborsStop).await.unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;

    let ttls: Vec<u16> = announced(&host).iter().map(|a| a.ttl).collect();
    assert_eq!(ttls, [120, 0, 120, 0]);
}

#[tokio::test(start_paused = true)]
async fn this_pcs_own_announcements_are_not_neighbors() {
    let host = host();
    let service = Service::new(host.clone());
    neighbors(&service, announce(true)).await.unwrap();
    neighbors(&service, start()).await.unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    let mut events = service.subscribe();

    let (_, own) = host.sent_frames().remove(0);
    host.receive_frame(LAB, &own);
    host.receive_frame(LAB, &frame(LLDP));

    let state = changed(&mut events).await;
    assert_eq!(state.neighbors.len(), 1);
    assert_eq!(state.neighbors[0].name.as_deref(), Some("core-sw-01"));
}

#[tokio::test(start_paused = true)]
async fn announcing_is_remembered() {
    let host = host();
    let service = Service::new(host.clone());
    neighbors(&service, announce(true)).await.unwrap();

    let restarted = Service::new(host);

    assert!(
        neighbors(&restarted, Request::NeighborsState)
            .await
            .unwrap()
            .announce
    );
}

#[tokio::test(start_paused = true)]
async fn a_failed_announcement_is_shown() {
    let host = host();
    host.set_failing("send_frame");
    let service = Service::new(host.clone());
    neighbors(&service, start()).await.unwrap();

    let state = neighbors(&service, announce(true)).await.unwrap();

    assert!(state.listening);
    assert!(state.error.unwrap().contains("announce"));
}
