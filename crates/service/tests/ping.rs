//! Seam 1: Allow ping through the service request interface, against the
//! fake host.

use std::sync::Arc;

use matools_host::Firewall;
use matools_host::fake::FakeHost;
use matools_host::firewall::{InboundRule, NetworkProfiles as HostProfiles, RuleProtocol};
use matools_protocol::firewall::{NetworkProfiles, PingSettings};
use matools_protocol::{ErrorReply, Event, Reply, Request};
use matools_service::Service;

const IPV4_RULE: &str = "MaTools – Allow ping (IPv4)";
const IPV6_RULE: &str = "MaTools – Allow ping (IPv6)";

fn profiles(domain: bool, private: bool, public: bool) -> NetworkProfiles {
    NetworkProfiles {
        domain,
        private,
        public,
    }
}

async fn ping(service: &Service, request: Request) -> Result<PingSettings, ErrorReply> {
    match service.handle(request).await? {
        Reply::FirewallPing(settings) => Ok(settings),
        other => panic!("expected ping settings, got {other:?}"),
    }
}

fn set(allowed: bool, profiles: NetworkProfiles, ipv6: bool) -> Request {
    Request::FirewallSetPing(PingSettings {
        allowed,
        profiles,
        ipv6,
    })
}

#[tokio::test]
async fn ping_is_blocked_at_first() {
    let service = Service::new(Arc::new(FakeHost::new()));

    let settings = ping(&service, Request::FirewallPing).await.unwrap();

    assert_eq!(
        settings,
        PingSettings {
            allowed: false,
            profiles: profiles(true, true, false),
            ipv6: true,
        }
    );
}

#[tokio::test]
async fn allowing_ping_adds_echo_rules_for_the_chosen_profiles() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());

    let settings = ping(&service, set(true, profiles(false, true, true), true))
        .await
        .unwrap();

    assert!(settings.allowed);
    let added = host.recorded_firewall_rule_additions();
    let expected_profiles = HostProfiles {
        domain: false,
        private: true,
        public: true,
    };
    assert_eq!(added.len(), 2);
    assert_eq!(added[0].name, IPV4_RULE);
    assert_eq!(added[0].protocol, RuleProtocol::IcmpV4Echo);
    assert_eq!(added[0].profiles, expected_profiles);
    assert_eq!(added[1].name, IPV6_RULE);
    assert_eq!(added[1].protocol, RuleProtocol::IcmpV6Echo);
    assert_eq!(added[1].profiles, expected_profiles);
}

#[tokio::test]
async fn ipv4_only_adds_no_icmpv6_rule() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());

    ping(&service, set(true, profiles(true, false, false), false))
        .await
        .unwrap();

    let names: Vec<String> = host.firewall_rules();
    assert_eq!(names, [IPV4_RULE]);
}

#[tokio::test]
async fn blocking_ping_removes_the_rules() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());
    ping(&service, set(true, profiles(true, true, false), true))
        .await
        .unwrap();

    let settings = ping(&service, set(false, profiles(true, true, false), true))
        .await
        .unwrap();

    assert!(!settings.allowed);
    assert!(host.firewall_rules().is_empty());
}

#[tokio::test]
async fn changing_profiles_replaces_the_rules() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());
    ping(&service, set(true, profiles(true, true, false), true))
        .await
        .unwrap();

    ping(&service, set(true, profiles(false, false, true), true))
        .await
        .unwrap();

    assert_eq!(
        host.firewall_rule_profiles(IPV4_RULE).unwrap(),
        Some(HostProfiles {
            domain: false,
            private: false,
            public: true
        })
    );
    assert_eq!(host.firewall_rules().len(), 2);
}

#[tokio::test]
async fn shows_which_profiles_answer_pings_now() {
    let host = Arc::new(FakeHost::new());
    host.add_firewall_rule(&InboundRule {
        name: IPV4_RULE.into(),
        description: String::new(),
        protocol: RuleProtocol::IcmpV4Echo,
        profiles: HostProfiles {
            domain: false,
            private: true,
            public: false,
        },
        interface: None,
        program: None,
    })
    .unwrap();
    let service = Service::new(host);

    let settings = ping(&service, Request::FirewallPing).await.unwrap();

    assert_eq!(
        settings,
        PingSettings {
            allowed: true,
            profiles: profiles(false, true, false),
            ipv6: false,
        }
    );
}

#[tokio::test]
async fn remembers_the_chosen_profiles_while_blocked() {
    let host = Arc::new(FakeHost::new());
    let first = Service::new(host.clone());
    ping(&first, set(false, profiles(false, false, true), false))
        .await
        .unwrap();
    drop(first);

    let restarted = Service::new(host);
    let settings = ping(&restarted, Request::FirewallPing).await.unwrap();

    assert_eq!(
        settings,
        PingSettings {
            allowed: false,
            profiles: profiles(false, false, true),
            ipv6: false,
        }
    );
}

#[tokio::test]
async fn allowing_ping_needs_a_network_profile() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());

    let reply = ping(&service, set(true, profiles(false, false, false), true)).await;

    assert_eq!(reply.unwrap_err().code, "no_profiles");
    assert!(host.firewall_rules().is_empty());
}

#[tokio::test]
async fn every_toolbox_hears_about_the_change() {
    let service = Service::new(Arc::new(FakeHost::new()));
    let mut events = service.subscribe();

    let settings = ping(&service, set(true, profiles(true, true, false), true))
        .await
        .unwrap();

    assert_eq!(
        events.try_recv().unwrap(),
        Event::FirewallPingChanged(settings)
    );
}
