//! Seam 1: the firewall rules a user keeps (Allow ping, ports opened in
//! Quick Actions) exist only while the service runs, so uninstalling the
//! Store version, which only stops the service, leaves none behind.

use std::sync::Arc;

use matools_host::fake::FakeHost;
use matools_protocol::firewall::{NetworkProfiles, OpenPort, PingSettings, PortProtocol};
use matools_protocol::{Reply, Request};
use matools_service::Service;

const PRIVATE: NetworkProfiles = NetworkProfiles {
    domain: false,
    private: true,
    public: false,
};

fn web_port() -> OpenPort {
    OpenPort {
        protocol: PortProtocol::Tcp,
        port: 8080,
        name: "Web test".into(),
    }
}

async fn keep_ping_and_a_port(service: &Service) {
    service
        .handle(Request::FirewallSetPing(PingSettings {
            allowed: true,
            profiles: PRIVATE,
            ipv6: false,
        }))
        .await
        .unwrap();
    service
        .handle(Request::FirewallOpenPort(web_port()))
        .await
        .unwrap();
}

fn matools_rules(host: &FakeHost) -> Vec<String> {
    host.firewall_rules()
        .into_iter()
        .filter(|name| name.starts_with("MaTools – "))
        .collect()
}

#[tokio::test]
async fn kept_rules_are_put_away_when_the_service_stops_and_back_when_it_starts() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());
    keep_ping_and_a_port(&service).await;
    assert_eq!(matools_rules(&host).len(), 2);

    service.put_away_kept_rules().await;
    assert!(
        matools_rules(&host).is_empty(),
        "{:?}",
        matools_rules(&host)
    );

    let restarted = Service::new(host.clone());
    restarted.put_back_kept_rules().await;

    let Ok(Reply::FirewallPing(ping)) = restarted.handle(Request::FirewallPing).await else {
        panic!("expected the ping settings");
    };
    assert!(ping.allowed);
    assert_eq!(ping.profiles, PRIVATE);
    let Ok(Reply::FirewallState(state)) = restarted.handle(Request::FirewallState).await else {
        panic!("expected the firewall state");
    };
    assert_eq!(state.open_ports, [web_port()]);
}

#[tokio::test]
async fn kept_rules_are_put_back_only_once() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());
    keep_ping_and_a_port(&service).await;
    service.put_away_kept_rules().await;
    service.put_back_kept_rules().await;

    // Closed by the user afterwards: a later start must not reopen it.
    service
        .handle(Request::FirewallClosePort(
            matools_protocol::firewall::ClosePort {
                protocol: PortProtocol::Tcp,
                port: 8080,
            },
        ))
        .await
        .unwrap();
    service.put_back_kept_rules().await;

    assert_eq!(matools_rules(&host).len(), 1, "only Allow ping");
}

#[tokio::test]
async fn with_nothing_kept_stopping_changes_nothing() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());

    service.put_away_kept_rules().await;
    service.put_back_kept_rules().await;

    assert!(host.recorded_firewall_rule_removals().is_empty());
    assert!(host.recorded_firewall_rule_additions().is_empty());
}
