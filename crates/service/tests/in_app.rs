//! Seam 1: MaTools without its service (the Microsoft Store version, ADR
//! 0007): the engine runs in the app and Windows asks before each change,
//! so there must be one prompt for a change and none for anything else.

use std::net::Ipv4Addr;
use std::sync::Arc;

use matools_client::Client;
use matools_host::adapters::{Adapter as HostAdapter, Ipv4Interface, LinkStatus};
use matools_host::fake::FakeHost;
use matools_host::firewall::{Direction, FirewallRule, NetworkProfiles, RuleProgram, RuleProtocol};
use matools_protocol::firewall::{ClosePort, OpenPort, PortProtocol, RulesReply};
use matools_protocol::quick::{Fix, FixRequest};
use matools_protocol::service::Permission;
use matools_protocol::sharing;
use matools_protocol::syslog::StartRequest;
use matools_protocol::{Event, Reply, Request};
use matools_service::{Service, transport};

const LAB: &str = "{22222222-2222-2222-2222-222222222222}";

fn host() -> Arc<FakeHost> {
    let host = Arc::new(FakeHost::new());
    host.set_asks_permission(true);
    host.set_adapters(vec![HostAdapter {
        id: LAB.into(),
        name: "Lab".into(),
        description: String::new(),
        status: LinkStatus::Up,
        speed_bps: None,
        mac: None,
        dhcp: false,
        addresses: vec![Ipv4Interface {
            address: Ipv4Addr::new(10, 0, 50, 1),
            prefix: 24,
        }],
        gateway: None,
        dns: vec![],
        dns_automatic: false,
    }]);
    host
}

fn start_syslog() -> Request {
    Request::SyslogStart(StartRequest {
        adapter_id: LAB.into(),
    })
}

fn connect(service: &Arc<Service>) -> Client {
    let (ours, theirs) = tokio::io::duplex(1024);
    transport::attach(service, theirs);
    Client::over(ours)
}

#[tokio::test]
async fn the_app_talks_to_the_engine_in_its_own_process() {
    let service = matools_service::open_in_app(host());
    let mut client = connect(&service);
    let mut listener = connect(&service);

    let Reply::ServiceStatus(status) = client.request(Request::ServiceStatus).await.unwrap() else {
        panic!("expected the status");
    };
    assert!(status.in_app);
    assert_eq!(status.permission, Permission::Administrator);

    client.request(start_syslog()).await.unwrap();
    // Others, such as the adapters as they are, may come first.
    loop {
        if let Event::ServerChanged(change) = listener.next_event().await.unwrap() {
            assert!(change.running);
            break;
        }
    }
}

#[tokio::test]
async fn a_server_asks_once_and_never_again_while_its_rule_is_there() {
    let host = host();
    let service = matools_service::open_in_app(host.clone());

    service.handle(start_syslog()).await.unwrap();
    assert_eq!(host.recorded_firewall_prompts(), 1);
    let rules = host.recorded_firewall_rule_additions();
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].protocol, RuleProtocol::Udp(514));
    assert_eq!(
        rules[0].program,
        Some(RuleProgram::MaTools),
        "the rule stays, so it must let in only traffic for MaTools"
    );

    service.handle(Request::SyslogStop).await.unwrap();
    service.handle(start_syslog()).await.unwrap();
    matools_service::close(&service).await;
    let again = matools_service::open_in_app(host.clone());
    again.handle(start_syslog()).await.unwrap();

    assert_eq!(host.recorded_firewall_prompts(), 1);
}

#[tokio::test]
async fn quitting_stops_the_servers_without_asking() {
    let host = host();
    let service = matools_service::open_in_app(host.clone());
    service.handle(start_syslog()).await.unwrap();

    matools_service::close(&service).await;

    let Reply::RunningServers(servers) = service.handle(Request::RunningServers).await.unwrap()
    else {
        panic!("expected the servers");
    };
    assert!(servers.running.is_empty());
    assert_eq!(host.recorded_firewall_prompts(), 1);
}

#[tokio::test]
async fn opening_and_closing_a_port_ask_once_each() {
    let host = host();
    let service = matools_service::open_in_app(host.clone());
    let open = |name: &str| {
        Request::FirewallOpenPort(OpenPort {
            protocol: PortProtocol::Tcp,
            port: 8080,
            name: name.into(),
        })
    };

    service.handle(open("Web test")).await.unwrap();
    service.handle(open("Another name")).await.unwrap();
    assert_eq!(host.recorded_firewall_prompts(), 2);
    service
        .handle(Request::FirewallClosePort(ClosePort {
            protocol: PortProtocol::Tcp,
            port: 8080,
        }))
        .await
        .unwrap();

    assert_eq!(host.recorded_firewall_prompts(), 3);
}

#[tokio::test]
async fn a_change_the_user_said_no_to_is_named_as_that() {
    let host = host();
    let service = matools_service::open_in_app(host.clone());
    host.set_declining(true);

    for request in [
        start_syslog(),
        Request::QuickFix(FixRequest { fix: Fix::FlushDns }),
        Request::FirewallOpenPort(OpenPort {
            protocol: PortProtocol::Udp,
            port: 5000,
            name: String::new(),
        }),
    ] {
        let method = request.method();
        let refused = service.handle(request).await.unwrap_err();
        assert_eq!(refused.code, "permission_declined", "{method}");
    }
    let Reply::RunningServers(servers) = service.handle(Request::RunningServers).await.unwrap()
    else {
        panic!("expected the servers");
    };
    assert!(servers.running.is_empty());
}

#[tokio::test]
async fn internet_sharing_asks_once_to_turn_on_and_once_to_turn_off() {
    let host = host_with_internet();
    let service = matools_service::open_in_app(host.clone());

    assert!(sharing(&service, share()).await.on);
    assert_eq!(host.recorded_sharing_changes(), 1);
    // MaTools can be closed in between: the note to undo it is saved.
    matools_service::close(&service).await;
    let again = matools_service::open_in_app(host.clone());
    assert!(sharing(&again, Request::SharingState).await.on);
    assert!(!sharing(&again, Request::SharingStop).await.on);

    assert_eq!(host.recorded_sharing_changes(), 2);
    let changes = host.recorded_ipv4_changes();
    assert_eq!(changes.len(), 1, "given back with the same prompt");
    assert_eq!(changes[0].0, LAB);
    let lab = host.adapters_now().into_iter().find(|a| a.id == LAB);
    let address = lab.unwrap().addresses[0].address;
    assert_eq!(address, Ipv4Addr::new(10, 0, 50, 1));
}

#[tokio::test]
async fn sharing_stays_as_it_was_after_a_no() {
    let host = host_with_internet();
    let service = matools_service::open_in_app(host.clone());

    host.set_declining(true);
    let refused = service.handle(share()).await.unwrap_err();
    assert_eq!(refused.code, "permission_declined");
    assert!(!sharing(&service, Request::SharingState).await.on);

    host.set_declining(false);
    sharing(&service, share()).await;
    host.set_declining(true);
    for request in [Request::SharingStop, share()] {
        let refused = service.handle(request).await.unwrap_err();
        assert_eq!(refused.code, "permission_declined");
        assert!(sharing(&service, Request::SharingState).await.on);
    }

    // The address to give back was not forgotten.
    host.set_declining(false);
    sharing(&service, Request::SharingStop).await;
    assert_eq!(host.recorded_ipv4_changes().len(), 1);
}

const WIFI: &str = "{11111111-1111-1111-1111-111111111111}";

fn host_with_internet() -> Arc<FakeHost> {
    let host = host();
    let mut adapters = host.adapters_now();
    let mut wifi = adapters[0].clone();
    wifi.id = WIFI.into();
    wifi.name = "Wi-Fi".into();
    wifi.dhcp = true;
    adapters.push(wifi);
    host.set_adapters(adapters);
    host
}

fn share() -> Request {
    Request::SharingStart(sharing::StartRequest {
        from: WIFI.into(),
        to: LAB.into(),
    })
}

async fn sharing(service: &Service, request: Request) -> sharing::SharingState {
    match service.handle(request).await.unwrap() {
        Reply::SharingState(state) => state,
        other => panic!("expected the sharing state, got {other:?}"),
    }
}

/// A server's rule as Windows lists it.
fn listed(name: &str) -> FirewallRule {
    FirewallRule {
        name: name.into(),
        description: String::new(),
        group: String::new(),
        direction: Direction::Inbound,
        allow: true,
        enabled: true,
        protocol: 17,
        local_ports: String::new(),
        remote_ports: String::new(),
        local_addresses: String::new(),
        remote_addresses: String::new(),
        program: String::new(),
        service: String::new(),
        profiles: NetworkProfiles::ALL,
    }
}

async fn rules(service: &Service, request: Request) -> RulesReply {
    match service.handle(request).await.unwrap() {
        Reply::FirewallRules(reply) => reply,
        other => panic!("expected the rules, got {other:?}"),
    }
}

#[tokio::test]
async fn the_rules_of_stopped_servers_go_with_one_prompt() {
    let host = host();
    host.set_windows_firewall_rules(vec![
        listed("MaTools – Syslog"),
        listed("MaTools – iperf3"),
        listed("MaTools – iperf3"),
        listed("MaTools – File Server"),
        listed("MaTools – Open TCP 8080: Web test"),
        listed("Someone else's"),
    ]);
    let service = matools_service::open_in_app(host.clone());
    service.handle(start_syslog()).await.unwrap();
    let before = host.recorded_firewall_prompts();

    let idle = rules(&service, Request::FirewallRules).await.idle;
    assert_eq!(idle, ["MaTools – File Server", "MaTools – iperf3"]);
    assert_eq!(
        host.recorded_firewall_prompts(),
        before,
        "looking asks nothing"
    );

    rules(&service, Request::FirewallRemoveIdleRules).await;
    assert_eq!(host.recorded_firewall_prompts(), before + 1);
    let removed = host.recorded_firewall_rule_removals();
    assert!(removed.ends_with(&["MaTools – File Server".into(), "MaTools – iperf3".into()]));

    matools_service::close(&service).await;
}
