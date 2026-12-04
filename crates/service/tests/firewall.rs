//! Seam 1: Quick Actions' firewall switches and opened ports through the
//! service request interface, against the fake host's firewall.

use std::sync::Arc;

use matools_host::fake::FakeHost;
use matools_host::firewall::{NetworkProfiles, RuleProtocol};
use matools_protocol::firewall::{
    ClosePort, FirewallState, GroupSwitch, OpenPort, PortProtocol, RuleGroup,
};
use matools_protocol::{ErrorReply, Event, Reply, Request};
use matools_service::Service;

const REMOTE_DESKTOP: &str = "@FirewallAPI.dll,-28752";
const FILE_SHARING: &str = "@FirewallAPI.dll,-28502";

const PRIVATE: NetworkProfiles = NetworkProfiles {
    domain: false,
    private: true,
    public: false,
};
const DOMAIN_PRIVATE: NetworkProfiles = NetworkProfiles {
    domain: true,
    private: true,
    public: false,
};

async fn firewall(service: &Service, request: Request) -> Result<FirewallState, ErrorReply> {
    match service.handle(request).await? {
        Reply::FirewallState(state) => Ok(state),
        other => panic!("expected the firewall state, got {other:?}"),
    }
}

fn switch(group: RuleGroup, enabled: bool) -> GroupSwitch {
    GroupSwitch { group, enabled }
}

fn open(protocol: PortProtocol, port: u16, name: &str) -> OpenPort {
    OpenPort {
        protocol,
        port,
        name: name.into(),
    }
}

#[tokio::test]
async fn the_switches_show_whether_windows_groups_are_on_where_they_are_meant_to_be() {
    let host = Arc::new(FakeHost::new());
    host.set_rule_group(REMOTE_DESKTOP, PRIVATE);
    host.set_rule_group(FILE_SHARING, PRIVATE);
    let service = Service::new(host);

    let state = firewall(&service, Request::FirewallState).await.unwrap();

    assert_eq!(
        state.groups,
        [
            switch(RuleGroup::RemoteDesktop, false),
            switch(RuleGroup::FileSharing, true),
            switch(RuleGroup::NetworkDiscovery, false),
        ],
        "Remote Desktop needs Domain too"
    );
    assert!(state.open_ports.is_empty());
}

#[tokio::test]
async fn a_switch_turns_its_group_on_and_off_and_tells_every_app() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());
    let mut events = service.subscribe();

    let on = firewall(
        &service,
        Request::FirewallSetGroup(switch(RuleGroup::RemoteDesktop, true)),
    )
    .await
    .unwrap();
    let off = firewall(
        &service,
        Request::FirewallSetGroup(switch(RuleGroup::RemoteDesktop, false)),
    )
    .await
    .unwrap();

    assert_eq!(on.groups[0], switch(RuleGroup::RemoteDesktop, true));
    assert_eq!(off.groups[0], switch(RuleGroup::RemoteDesktop, false));
    assert_eq!(
        host.recorded_rule_group_changes(),
        [
            (REMOTE_DESKTOP.to_string(), DOMAIN_PRIVATE, true),
            (REMOTE_DESKTOP.to_string(), DOMAIN_PRIVATE, false),
        ]
    );
    assert_eq!(events.recv().await.unwrap(), Event::FirewallChanged(on));
    assert_eq!(events.recv().await.unwrap(), Event::FirewallChanged(off));
}

#[tokio::test]
async fn an_opened_port_is_a_named_rule_listed_until_it_is_closed() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());

    firewall(
        &service,
        Request::FirewallOpenPort(open(PortProtocol::Udp, 514, "Syslog")),
    )
    .await
    .unwrap();
    let state = firewall(
        &service,
        Request::FirewallOpenPort(open(PortProtocol::Tcp, 8080, " Web test ")),
    )
    .await
    .unwrap();

    assert_eq!(
        state.open_ports,
        [
            open(PortProtocol::Tcp, 8080, "Web test"),
            open(PortProtocol::Udp, 514, "Syslog"),
        ]
    );
    let added = host.recorded_firewall_rule_additions();
    assert_eq!(added[1].name, "MaTools – Open TCP 8080: Web test");
    assert_eq!(added[1].protocol, RuleProtocol::Tcp(8080));
    assert_eq!(added[1].profiles, NetworkProfiles::ALL);

    // The rules are the list: a restarted service finds them again.
    let restarted = Service::new(host.clone());
    assert_eq!(
        firewall(&restarted, Request::FirewallState)
            .await
            .unwrap()
            .open_ports,
        state.open_ports
    );

    let closed = firewall(
        &restarted,
        Request::FirewallClosePort(ClosePort {
            protocol: PortProtocol::Tcp,
            port: 8080,
        }),
    )
    .await
    .unwrap();
    assert_eq!(closed.open_ports, [open(PortProtocol::Udp, 514, "Syslog")]);
    assert_eq!(host.firewall_rules(), ["MaTools – Open UDP 514: Syslog"]);
}

#[tokio::test]
async fn opening_a_port_again_renames_it_rather_than_adding_another() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());

    for name in ["Web test", ""] {
        firewall(
            &service,
            Request::FirewallOpenPort(open(PortProtocol::Tcp, 8080, name)),
        )
        .await
        .unwrap();
    }

    assert_eq!(host.firewall_rules(), ["MaTools – Open TCP 8080"]);
}

#[tokio::test]
async fn other_rules_are_never_listed_or_closed() {
    let host = Arc::new(FakeHost::new());
    host.set_firewall_rules([
        "Core Networking – DNS (UDP-Out)",
        "MaTools – Allow ping (IPv4)",
    ]);
    let service = Service::new(host.clone());

    let state = firewall(&service, Request::FirewallState).await.unwrap();
    let error = firewall(
        &service,
        Request::FirewallClosePort(ClosePort {
            protocol: PortProtocol::Udp,
            port: 53,
        }),
    )
    .await
    .unwrap_err();

    assert!(state.open_ports.is_empty());
    assert_eq!(error.code, "unknown_port");
    assert_eq!(host.firewall_rules().len(), 2);
}

#[tokio::test]
async fn what_cannot_be_opened_is_refused() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());

    for (request, code) in [
        (open(PortProtocol::Tcp, 0, "Zero"), "invalid_port"),
        (open(PortProtocol::Tcp, 80, &"x".repeat(41)), "invalid_name"),
        (open(PortProtocol::Tcp, 80, "two\nlines"), "invalid_name"),
    ] {
        let error = firewall(&service, Request::FirewallOpenPort(request))
            .await
            .unwrap_err();
        assert_eq!(error.code, code);
    }
    assert!(host.recorded_firewall_rule_additions().is_empty());
}

#[tokio::test]
async fn a_switch_that_fails_says_so() {
    let host = Arc::new(FakeHost::new());
    host.set_failing("enable_rule_group");
    let service = Service::new(host);

    let error = firewall(
        &service,
        Request::FirewallSetGroup(switch(RuleGroup::FileSharing, true)),
    )
    .await
    .unwrap_err();

    assert_eq!(error.code, "firewall_failed");
}
