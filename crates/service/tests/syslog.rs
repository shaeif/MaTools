//! Seam 1: the Syslog receiver, and the firewall rules every server has
//! while it runs, through the service request interface against the fake
//! host. Messages are injected as UDP datagrams through the fake.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use matools_host::adapters::{Adapter as HostAdapter, Ipv4Interface, LinkStatus};
use matools_host::fake::FakeHost;
use matools_host::firewall::RuleProtocol;
use matools_protocol::service::{RunningServersReply, Server, ServerChange};
use matools_protocol::syslog::{Severity, StartRequest, SyslogMessage, SyslogState};
use matools_protocol::{ErrorReply, Event, Reply, Request};
use matools_service::Service;
use tokio::sync::broadcast;

const ETHERNET: &str = "{11111111-1111-1111-1111-111111111111}";
const LAB: &str = "{22222222-2222-2222-2222-222222222222}";
const ETHERNET_ADDRESS: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 23);
const LAB_ADDRESS: Ipv4Addr = Ipv4Addr::new(10, 0, 50, 1);
const SWITCH: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 50);

fn adapter(id: &str, name: &str, address: Option<Ipv4Addr>) -> HostAdapter {
    HostAdapter {
        id: id.into(),
        name: name.into(),
        description: String::new(),
        status: LinkStatus::Up,
        speed_bps: Some(1_000_000_000),
        mac: None,
        dhcp: false,
        addresses: address
            .map(|address| Ipv4Interface {
                address,
                prefix: 24,
            })
            .into_iter()
            .collect(),
        gateway: None,
        dns: vec![],
        dns_automatic: false,
    }
}

fn service() -> (Arc<FakeHost>, Arc<Service>) {
    let host = Arc::new(FakeHost::new());
    host.set_adapters(vec![
        adapter(ETHERNET, "Ethernet", Some(ETHERNET_ADDRESS)),
        adapter(LAB, "Lab", Some(LAB_ADDRESS)),
    ]);
    let service = Service::new(host.clone());
    (host, service)
}

async fn syslog(service: &Service, request: Request) -> Result<SyslogState, ErrorReply> {
    match service.handle(request).await? {
        Reply::SyslogState(state) => Ok(state),
        other => panic!("expected the syslog state, got {other:?}"),
    }
}

fn start(adapter_id: &str) -> Request {
    Request::SyslogStart(StartRequest {
        adapter_id: adapter_id.into(),
    })
}

async fn messages(service: &Service) -> Vec<SyslogMessage> {
    match service.handle(Request::SyslogMessages).await.unwrap() {
        Reply::SyslogMessages(reply) => reply.messages,
        other => panic!("expected messages, got {other:?}"),
    }
}

fn from_switch() -> SocketAddr {
    SocketAddr::from((SWITCH, 51_000))
}

fn to(address: Ipv4Addr) -> SocketAddr {
    SocketAddr::from((address, 514))
}

/// The next syslog message event, skipping any other events.
async fn next_message(events: &mut broadcast::Receiver<Event>) -> SyslogMessage {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Event::SyslogMessage(message) = events.recv().await.expect("events") {
                return message;
            }
        }
    })
    .await
    .expect("a syslog message")
}

/// Waits until the service has taken in `count` messages.
async fn wait_for_messages(service: &Service, count: usize) -> Vec<SyslogMessage> {
    for _ in 0..500 {
        let now = messages(service).await;
        if now.len() >= count {
            return now;
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    panic!("the messages never arrived");
}

#[tokio::test]
async fn messages_from_a_device_appear_live_with_their_severity_and_device() {
    let (host, service) = service();
    syslog(&service, start(ETHERNET)).await.unwrap();
    let mut events = service.subscribe();

    let delivered = host.deliver_udp(
        from_switch(),
        to(ETHERNET_ADDRESS),
        b"<187>52: core-sw-01: *Mar  1 00:12:34.567: %LINK-3-UPDOWN: Interface Gi1/0/12, changed state to down",
    );
    let message = next_message(&mut events).await;

    assert!(delivered);
    assert_eq!(
        message,
        SyslogMessage {
            id: 1,
            received_at: FakeHost::start_time()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_millis() as u64,
            from: IpAddr::V4(SWITCH),
            device: "core-sw-01".into(),
            severity: Severity::Error,
            facility: 23,
            text: "%LINK-3-UPDOWN: Interface Gi1/0/12, changed state to down".into(),
        }
    );
}

#[tokio::test]
async fn a_device_that_gives_no_name_is_shown_by_its_address() {
    let (host, service) = service();
    syslog(&service, start(ETHERNET)).await.unwrap();
    let mut events = service.subscribe();

    host.deliver_udp(from_switch(), to(ETHERNET_ADDRESS), b"<12>link flapped");
    let message = next_message(&mut events).await;

    assert_eq!(message.device, "192.168.1.50");
    assert_eq!(message.severity, Severity::Warning);
    assert_eq!(message.text, "link flapped");
}

#[tokio::test]
async fn starting_adds_the_syslog_rule_limited_to_the_adapter() {
    let (host, service) = service();
    let mut events = service.subscribe();

    let state = syslog(&service, start(ETHERNET)).await.unwrap();

    assert!(state.running);
    assert_eq!(state.adapter_id.as_deref(), Some(ETHERNET));
    assert_eq!(state.address, Some(ETHERNET_ADDRESS));
    let added = host.recorded_firewall_rule_additions();
    assert_eq!(added.len(), 1);
    assert_eq!(added[0].name, "MaTools – Syslog");
    assert_eq!(added[0].protocol, RuleProtocol::Udp(514));
    assert_eq!(added[0].interface.as_deref(), Some("Ethernet"));
    assert!(host.udp_bound(to(ETHERNET_ADDRESS)));
    assert_eq!(
        events.try_recv().unwrap(),
        Event::ServerChanged(ServerChange {
            server: Server::Syslog,
            running: true
        })
    );
    assert_eq!(
        service.handle(Request::RunningServers).await,
        Ok(Reply::RunningServers(RunningServersReply {
            running: vec![Server::Syslog]
        }))
    );
}

#[tokio::test]
async fn stopping_removes_the_rule_and_closes_the_port() {
    let (host, service) = service();
    syslog(&service, start(ETHERNET)).await.unwrap();
    let mut events = service.subscribe();

    let state = syslog(&service, Request::SyslogStop).await.unwrap();

    assert!(!state.running);
    assert_eq!(state.address, None);
    assert_eq!(state.adapter_id.as_deref(), Some(ETHERNET), "remembered");
    assert!(
        !host
            .firewall_rules()
            .contains(&"MaTools – Syslog".to_string())
    );
    assert!(!host.udp_bound(to(ETHERNET_ADDRESS)));
    assert_eq!(
        events.try_recv().unwrap(),
        Event::ServerChanged(ServerChange {
            server: Server::Syslog,
            running: false
        })
    );
    assert_eq!(
        service.handle(Request::RunningServers).await,
        Ok(Reply::RunningServers(RunningServersReply {
            running: vec![]
        }))
    );
}

#[tokio::test]
async fn keeps_receiving_while_no_widget_is_open() {
    let (host, service) = service();
    syslog(&service, start(ETHERNET)).await.unwrap();

    // Nobody is subscribed: every widget is closed.
    host.deliver_udp(from_switch(), to(ETHERNET_ADDRESS), b"<14>first");
    host.deliver_udp(from_switch(), to(ETHERNET_ADDRESS), b"<14>second");
    let received = wait_for_messages(&service, 2).await;

    let texts: Vec<_> = received.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(texts, ["first", "second"]);
    assert_eq!(received[1].id, 2);
}

#[tokio::test]
async fn keeps_only_the_newest_messages() {
    let (host, service) = service();
    syslog(&service, start(ETHERNET)).await.unwrap();

    for n in 0..5_001 {
        host.deliver_udp(
            from_switch(),
            to(ETHERNET_ADDRESS),
            format!("<14>message {n}").as_bytes(),
        );
    }
    let mut kept = wait_for_messages(&service, 5_000).await;
    while kept.last().map(|m| m.id) != Some(5_001) {
        tokio::time::sleep(Duration::from_millis(2)).await;
        kept = messages(&service).await;
    }

    assert_eq!(kept.len(), 5_000);
    assert_eq!(kept[0].text, "message 1");
}

#[tokio::test]
async fn starting_on_another_adapter_moves_the_receiver_and_its_rule() {
    let (host, service) = service();
    syslog(&service, start(ETHERNET)).await.unwrap();

    let state = syslog(&service, start(LAB)).await.unwrap();

    assert_eq!(state.address, Some(LAB_ADDRESS));
    assert!(!host.udp_bound(to(ETHERNET_ADDRESS)));
    assert!(host.udp_bound(to(LAB_ADDRESS)));
    let syslog_rules = host
        .firewall_rules()
        .into_iter()
        .filter(|name| name == "MaTools – Syslog")
        .count();
    assert_eq!(syslog_rules, 1);
    let last = host.recorded_firewall_rule_additions().pop().unwrap();
    assert_eq!(last.interface.as_deref(), Some("Lab"));
}

#[tokio::test]
async fn a_port_another_program_holds_is_reported() {
    let (host, service) = service();
    host.set_udp_in_use(to(ETHERNET_ADDRESS));

    let error = syslog(&service, start(ETHERNET)).await.unwrap_err();

    assert_eq!(error.code, "port_in_use");
    assert!(host.recorded_firewall_rule_additions().is_empty());
    assert!(
        !syslog(&service, Request::SyslogState)
            .await
            .unwrap()
            .running
    );
}

#[tokio::test]
async fn an_adapter_without_an_address_cannot_receive() {
    let host = Arc::new(FakeHost::new());
    host.set_adapters(vec![adapter(ETHERNET, "Ethernet", None)]);
    let service = Service::new(host);

    let error = syslog(&service, start(ETHERNET)).await.unwrap_err();

    assert_eq!(error.code, "no_address");
}

#[tokio::test]
async fn an_unknown_adapter_is_reported() {
    let (_host, service) = service();

    let error = syslog(&service, start("{gone}")).await.unwrap_err();

    assert_eq!(error.code, "adapter_not_found");
}

#[tokio::test]
async fn the_chosen_adapter_is_remembered_after_a_restart() {
    let (host, service) = service();
    syslog(&service, start(LAB)).await.unwrap();
    drop(service);

    let restarted = Service::new(host.clone());
    let state = syslog(&restarted, Request::SyslogState).await.unwrap();

    assert!(!state.running);
    assert_eq!(state.adapter_id.as_deref(), Some(LAB));
    assert_eq!(state.address, None);
}

#[tokio::test]
async fn leftover_server_rules_are_removed_as_the_service_starts() {
    let host = Arc::new(FakeHost::new());
    host.set_firewall_rules([
        "MaTools – Syslog",
        "MaTools – DHCP Server",
        "MaTools – Allow ping (IPv4)",
        "Core Networking - DHCP (DHCP-In)",
    ]);
    let service = Service::new(host.clone());

    service.start_up();

    assert_eq!(
        host.firewall_rules(),
        [
            "MaTools – Allow ping (IPv4)",
            "Core Networking - DHCP (DHCP-In)"
        ]
    );
}

#[tokio::test]
async fn stopping_the_service_stops_its_servers_and_closes_their_rules() {
    let (host, service) = service();
    syslog(&service, start(LAB)).await.unwrap();
    assert!(!host.firewall_rules().is_empty());

    // What uninstalling the Store version, an update or shutting down does.
    service.stop_servers().await;

    assert!(
        host.firewall_rules().is_empty(),
        "{:?}",
        host.firewall_rules()
    );
    assert_eq!(
        service.handle(Request::RunningServers).await,
        Ok(Reply::RunningServers(RunningServersReply {
            running: vec![]
        }))
    );
}
