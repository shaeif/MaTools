//! Seam 1: Windows Firewall's rules in the Routing tool, through the
//! service request interface against the fake host's firewall.

use std::sync::Arc;

use matools_host::fake::FakeHost;
use matools_host::firewall::{
    ANY_PROTOCOL, Direction, FirewallRule, NetworkProfiles as HostProfiles,
};
use matools_protocol::firewall::{
    EnableRuleRequest, NetworkProfiles, Rule, RuleDirection, UpdateRuleRequest,
};
use matools_protocol::{ErrorReply, Reply, Request};
use matools_service::Service;

fn windows_own() -> FirewallRule {
    FirewallRule {
        name: "Core Networking".into(),
        description: String::new(),
        group: "@FirewallAPI.dll,-25000".into(),
        direction: Direction::Inbound,
        allow: true,
        enabled: true,
        protocol: ANY_PROTOCOL,
        local_ports: String::new(),
        remote_ports: String::new(),
        local_addresses: "*".into(),
        remote_addresses: "*".into(),
        program: String::new(),
        service: String::new(),
        profiles: HostProfiles::ALL,
    }
}

fn web() -> Rule {
    Rule {
        name: "Web test".into(),
        description: String::new(),
        group: String::new(),
        direction: RuleDirection::Inbound,
        allow: true,
        enabled: true,
        protocol: 6,
        local_ports: "80,8080-8090".into(),
        remote_ports: String::new(),
        local_addresses: String::new(),
        remote_addresses: "LocalSubnet,10.0.0.0/8".into(),
        program: String::new(),
        service: String::new(),
        profiles: NetworkProfiles {
            domain: false,
            private: true,
            public: false,
        },
    }
}

fn service() -> Arc<Service> {
    let host = Arc::new(FakeHost::new());
    host.set_windows_firewall_rules(vec![windows_own()]);
    Service::new(host)
}

async fn ask(service: &Service, request: Request) -> Result<Vec<Rule>, ErrorReply> {
    match service.handle(request).await? {
        Reply::FirewallRules(reply) => Ok(reply.rules),
        other => panic!("expected the rules, got {other:?}"),
    }
}

#[tokio::test]
async fn adds_changes_switches_and_removes_a_rule() {
    let service = service();

    let rules = ask(&service, Request::FirewallAddRule(web()))
        .await
        .unwrap();
    assert_eq!(rules.len(), 2);
    assert_eq!(rules[1], web());

    let blocked = Rule {
        allow: false,
        ..web()
    };
    let update = Request::FirewallUpdateRule(Box::new(UpdateRuleRequest {
        from: web(),
        to: blocked.clone(),
    }));
    assert_eq!(ask(&service, update).await.unwrap()[1], blocked);

    let off = Request::FirewallEnableRule(EnableRuleRequest {
        rule: blocked.clone(),
        enabled: false,
    });
    assert!(!ask(&service, off).await.unwrap()[1].enabled);

    let rules = ask(&service, Request::FirewallRemoveRule(blocked))
        .await
        .unwrap();
    assert_eq!(rules.len(), 1);
}

#[tokio::test]
async fn rules_that_came_with_windows_are_only_switched() {
    let service = service();
    let own = ask(&service, Request::FirewallRules)
        .await
        .unwrap()
        .remove(0);

    let removed = ask(&service, Request::FirewallRemoveRule(own.clone())).await;
    assert_eq!(removed.unwrap_err().code, "rule_protected");
    let changed = Request::FirewallUpdateRule(Box::new(UpdateRuleRequest {
        from: own.clone(),
        to: web(),
    }));
    assert_eq!(
        ask(&service, changed).await.unwrap_err().code,
        "rule_protected"
    );

    let off = Request::FirewallEnableRule(EnableRuleRequest {
        rule: own,
        enabled: false,
    });
    assert!(!ask(&service, off).await.unwrap()[0].enabled);
}

#[tokio::test]
async fn refuses_what_windows_firewall_could_not_take() {
    let service = service();
    let add = |change: fn(&mut Rule)| {
        let mut rule = web();
        change(&mut rule);
        Request::FirewallAddRule(rule)
    };

    for (code, request) in [
        ("invalid_rule", add(|r| r.name = "  ".into())),
        ("invalid_rule", add(|r| r.name = "a|b".into())),
        ("invalid_rule", add(|r| r.profiles.private = false)),
        ("invalid_ports", add(|r| r.local_ports = "80;443".into())),
        ("invalid_ports", add(|r| r.local_ports = "90-80".into())),
        ("invalid_ports", add(|r| r.remote_ports = "70000".into())),
        (
            "invalid_addresses",
            add(|r| r.remote_addresses = "10.0.0.0/33".into()),
        ),
        (
            "invalid_addresses",
            add(|r| r.local_addresses = "my-pc".into()),
        ),
    ] {
        assert_eq!(ask(&service, request).await.unwrap_err().code, code);
    }
    assert_eq!(
        ask(&service, Request::FirewallRules).await.unwrap().len(),
        1
    );
}

#[tokio::test]
async fn a_rule_changed_meanwhile_is_not_touched() {
    let service = service();

    let gone = ask(&service, Request::FirewallRemoveRule(web())).await;

    assert_eq!(gone.unwrap_err().code, "rule_not_found");
}
