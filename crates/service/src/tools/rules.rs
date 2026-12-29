//! Windows Firewall's rules: shows them all, and adds, changes, switches
//! and removes them. Rules that came with Windows are only switched.

use std::io;
use std::net::IpAddr;

use matools_host::firewall::{
    Direction, FirewallRule, FirewallRuleChange, NetworkProfiles as HostProfiles,
};
use matools_protocol::ErrorReply;
use matools_protocol::firewall::{
    EnableRuleRequest, NetworkProfiles, Rule, RuleDirection, RulesReply, UpdateRuleRequest,
};

use super::ip_config::blocking;
use crate::{Service, servers};

/// The longest name, port list or other text a rule may have here.
const MAX_TEXT: usize = 1000;

pub(crate) async fn list(service: &Service) -> Result<RulesReply, ErrorReply> {
    let host = service.host_handle();
    let rules = blocking(move || host.windows_firewall_rules())
        .await
        .map_err(|error| ErrorReply {
            code: "rules_unavailable".into(),
            detail: error.to_string(),
        })?;
    let idle = servers::idle_rule_names(service)
        .into_iter()
        .filter(|name| rules.iter().any(|rule| rule.name == *name))
        .map(str::to_owned)
        .collect();
    Ok(RulesReply {
        rules: rules.into_iter().map(from_host).collect(),
        idle,
    })
}

/// Removes the rules of servers that aren't running, all in one change, so
/// that Windows asks at most once.
pub(crate) async fn remove_idle(service: &Service) -> Result<RulesReply, ErrorReply> {
    let names = list(service).await?.idle;
    if !names.is_empty() {
        let host = service.host_handle();
        let removing = names.clone();
        blocking(move || host.replace_firewall_rules(&removing, &[]))
            .await
            .map_err(|error| {
                tracing::warn!(%error, "the stopped servers' rules could not be removed");
                ErrorReply {
                    code: "change_failed".into(),
                    detail: error.to_string(),
                }
            })?;
        tracing::info!(?names, "removed the rules of stopped servers");
    }
    list(service).await
}

pub(crate) async fn add(service: &Service, rule: Rule) -> Result<RulesReply, ErrorReply> {
    let rule = checked(rule, None)?;
    if rule.built_in() {
        return Err(invalid("that group is Windows' own"));
    }
    change(service, FirewallRuleChange::Add(to_host(rule))).await
}

pub(crate) async fn update(
    service: &Service,
    request: UpdateRuleRequest,
) -> Result<RulesReply, ErrorReply> {
    protect(&request.from)?;
    let mut to = checked(request.to, Some(&request.from))?;
    // Not shown, so not changed.
    to.group.clone_from(&request.from.group);
    to.service.clone_from(&request.from.service);
    change(
        service,
        FirewallRuleChange::Update {
            from: Box::new(to_host(request.from)),
            to: Box::new(to_host(to)),
        },
    )
    .await
}

pub(crate) async fn enable(
    service: &Service,
    request: EnableRuleRequest,
) -> Result<RulesReply, ErrorReply> {
    change(
        service,
        FirewallRuleChange::Enable(to_host(request.rule), request.enabled),
    )
    .await
}

pub(crate) async fn remove(service: &Service, rule: Rule) -> Result<RulesReply, ErrorReply> {
    protect(&rule)?;
    change(service, FirewallRuleChange::Remove(to_host(rule))).await
}

async fn change(service: &Service, change: FirewallRuleChange) -> Result<RulesReply, ErrorReply> {
    let (what, name) = match &change {
        FirewallRuleChange::Add(rule) => ("added", rule.name.clone()),
        FirewallRuleChange::Update { to, .. } => ("changed", to.name.clone()),
        FirewallRuleChange::Enable(rule, true) => ("switched on", rule.name.clone()),
        FirewallRuleChange::Enable(rule, false) => ("switched off", rule.name.clone()),
        FirewallRuleChange::Remove(rule) => ("removed", rule.name.clone()),
    };
    let host = service.host_handle();
    blocking(move || host.change_firewall_rule(&change))
        .await
        .map_err(|error| {
            tracing::warn!(%error, %name, "a firewall rule could not be {what}");
            ErrorReply {
                code: if error.kind() == io::ErrorKind::NotFound {
                    "rule_not_found"
                } else {
                    "change_failed"
                }
                .into(),
                detail: error.to_string(),
            }
        })?;
    tracing::info!(%name, "firewall rule {what}");
    list(service).await
}

fn protect(rule: &Rule) -> Result<(), ErrorReply> {
    if rule.built_in() {
        return Err(ErrorReply {
            code: "rule_protected".into(),
            detail: "a rule that came with Windows can only be switched on or off".into(),
        });
    }
    Ok(())
}

/// The rule tidied up, if Windows could take it. What is still as in
/// `before` came from Windows and isn't checked.
fn checked(mut rule: Rule, before: Option<&Rule>) -> Result<Rule, ErrorReply> {
    for text in [
        &mut rule.name,
        &mut rule.description,
        &mut rule.local_ports,
        &mut rule.remote_ports,
        &mut rule.local_addresses,
        &mut rule.remote_addresses,
        &mut rule.program,
    ] {
        *text = text.trim().to_owned();
        // Windows separates the parts of a stored rule with `|`.
        if text.contains('|') || text.chars().any(char::is_control) {
            return Err(invalid("a rule can't contain | or line breaks"));
        }
        if text.chars().count() > MAX_TEXT {
            return Err(invalid("that is too long"));
        }
    }
    if rule.name.is_empty() || rule.name.eq_ignore_ascii_case("all") {
        return Err(invalid("a rule needs a name"));
    }
    if !(0..=256).contains(&rule.protocol) {
        return Err(invalid("a protocol number is 0 to 255"));
    }
    if !(rule.profiles.domain || rule.profiles.private || rule.profiles.public) {
        return Err(invalid("a rule needs at least one network type"));
    }
    if !matches!(rule.protocol, 6 | 17) {
        rule.local_ports.clear();
        rule.remote_ports.clear();
    }
    let same = |field: fn(&Rule) -> &String| before.is_some_and(|b| field(b) == field(&rule));
    if !same(|r| &r.local_ports) && !valid_list(&rule.local_ports, is_port) {
        return Err(bad("invalid_ports", &rule.local_ports));
    }
    if !same(|r| &r.remote_ports) && !valid_list(&rule.remote_ports, is_port) {
        return Err(bad("invalid_ports", &rule.remote_ports));
    }
    if !same(|r| &r.local_addresses) && !valid_list(&rule.local_addresses, is_address) {
        return Err(bad("invalid_addresses", &rule.local_addresses));
    }
    if !same(|r| &r.remote_addresses) && !valid_list(&rule.remote_addresses, is_address) {
        return Err(bad("invalid_addresses", &rule.remote_addresses));
    }
    for ports in [&mut rule.local_ports, &mut rule.remote_ports] {
        ports.retain(|c| c != ' ');
    }
    for addresses in [&mut rule.local_addresses, &mut rule.remote_addresses] {
        addresses.retain(|c| c != ' ');
    }
    Ok(rule)
}

fn valid_list(list: &str, valid: fn(&str) -> bool) -> bool {
    list.is_empty() || list == "*" || list.split(',').all(|item| valid(item.trim()))
}

fn is_port(item: &str) -> bool {
    let number = |text: &str| text.trim().parse::<u16>().ok();
    match item.split_once('-') {
        Some((first, last)) => matches!(
            (number(first), number(last)),
            (Some(first), Some(last)) if first <= last
        ),
        None => number(item).is_some(),
    }
}

fn is_address(item: &str) -> bool {
    const WORDS: [&str; 5] = ["LocalSubnet", "DNS", "DHCP", "WINS", "DefaultGateway"];
    if WORDS.iter().any(|word| word.eq_ignore_ascii_case(item)) {
        return true;
    }
    let address = |text: &str| text.trim().parse::<IpAddr>().ok();
    if let Some((network, mask)) = item.split_once('/') {
        return match address(network) {
            Some(IpAddr::V4(_)) => {
                mask.parse::<u8>().is_ok_and(|p| p <= 32)
                    || mask.parse::<std::net::Ipv4Addr>().is_ok()
            }
            Some(IpAddr::V6(_)) => mask.parse::<u8>().is_ok_and(|p| p <= 128),
            None => false,
        };
    }
    match item.split_once('-') {
        Some((first, last)) => matches!(
            (address(first), address(last)),
            (Some(first), Some(last)) if first.is_ipv4() == last.is_ipv4() && first <= last
        ),
        None => address(item).is_some(),
    }
}

fn invalid(reason: &str) -> ErrorReply {
    ErrorReply {
        code: "invalid_rule".into(),
        detail: reason.into(),
    }
}

fn bad(code: &str, value: &str) -> ErrorReply {
    ErrorReply {
        code: code.into(),
        detail: value.into(),
    }
}

fn from_host(rule: FirewallRule) -> Rule {
    Rule {
        name: rule.name,
        description: rule.description,
        group: rule.group,
        direction: match rule.direction {
            Direction::Inbound => RuleDirection::Inbound,
            Direction::Outbound => RuleDirection::Outbound,
        },
        allow: rule.allow,
        enabled: rule.enabled,
        protocol: rule.protocol,
        local_ports: rule.local_ports,
        remote_ports: rule.remote_ports,
        local_addresses: rule.local_addresses,
        remote_addresses: rule.remote_addresses,
        program: rule.program,
        service: rule.service,
        profiles: NetworkProfiles {
            domain: rule.profiles.domain,
            private: rule.profiles.private,
            public: rule.profiles.public,
        },
    }
}

fn to_host(rule: Rule) -> FirewallRule {
    FirewallRule {
        name: rule.name,
        description: rule.description,
        group: rule.group,
        direction: match rule.direction {
            RuleDirection::Inbound => Direction::Inbound,
            RuleDirection::Outbound => Direction::Outbound,
        },
        allow: rule.allow,
        enabled: rule.enabled,
        protocol: rule.protocol,
        local_ports: rule.local_ports,
        remote_ports: rule.remote_ports,
        local_addresses: rule.local_addresses,
        remote_addresses: rule.remote_addresses,
        program: rule.program,
        service: rule.service,
        profiles: HostProfiles {
            domain: rule.profiles.domain,
            private: rule.profiles.private,
            public: rule.profiles.public,
        },
    }
}
