//! Quick Actions' firewall switches and opened ports.
//!
//! The switches turn groups of Windows' own rules on and off, on the
//! profiles each is meant for. An opened port is an inbound rule named
//! "MaTools – Open TCP 8080: Web test"; the rules themselves are the list,
//! so it lasts and stays true to what Windows has.

use std::io;

use matools_host::Host;
use matools_host::firewall::{InboundRule, NetworkProfiles, RuleProtocol};
use matools_protocol::firewall::{
    ClosePort, FirewallState, GroupSwitch, MAX_PORT_NAME, OpenPort, PortProtocol, RuleGroup,
};
use matools_protocol::{ErrorReply, Event};

use crate::Service;

const GROUPS: [RuleGroup; 3] = [
    RuleGroup::RemoteDesktop,
    RuleGroup::FileSharing,
    RuleGroup::NetworkDiscovery,
];

const OPEN_PREFIX: &str = "MaTools – Open ";

/// Windows' name for a group (the same in every language) and where it
/// is switched.
fn windows_group(group: RuleGroup) -> (&'static str, NetworkProfiles) {
    let private = NetworkProfiles {
        domain: false,
        private: true,
        public: false,
    };
    match group {
        RuleGroup::RemoteDesktop => (
            "@FirewallAPI.dll,-28752",
            NetworkProfiles {
                domain: true,
                ..private
            },
        ),
        RuleGroup::FileSharing => ("@FirewallAPI.dll,-28502", private),
        RuleGroup::NetworkDiscovery => ("@FirewallAPI.dll,-32752", private),
    }
}

pub(crate) async fn state(service: &Service) -> Result<FirewallState, ErrorReply> {
    let host = service.host_handle();
    blocking(move || read(host.as_ref())).await
}

pub(crate) async fn set_group(
    service: &Service,
    switch: GroupSwitch,
) -> Result<FirewallState, ErrorReply> {
    let host = service.host_handle();
    let now = blocking(move || {
        let (group, profiles) = windows_group(switch.group);
        host.enable_rule_group(group, profiles, switch.enabled)?;
        read(host.as_ref())
    })
    .await?;
    tracing::info!(group = ?switch.group, enabled = switch.enabled, "firewall group switched");
    service.publish(Event::FirewallChanged(now.clone()));
    Ok(now)
}

pub(crate) async fn open_port(
    service: &Service,
    request: OpenPort,
) -> Result<FirewallState, ErrorReply> {
    if request.port == 0 {
        return Err(ErrorReply {
            code: "invalid_port".into(),
            detail: "choose a port from 1 to 65535".into(),
        });
    }
    let name = request.name.trim().to_string();
    if name.chars().count() > MAX_PORT_NAME || name.chars().any(char::is_control) {
        return Err(ErrorReply {
            code: "invalid_name".into(),
            detail: format!("a name of at most {MAX_PORT_NAME} characters"),
        });
    }
    let opened = OpenPort {
        protocol: request.protocol,
        port: request.port,
        name,
    };
    let host = service.host_handle();
    let rule = InboundRule {
        name: rule_name(&opened),
        description: "Opened with MaTools Quick Actions".into(),
        protocol: match opened.protocol {
            PortProtocol::Tcp => RuleProtocol::Tcp(opened.port),
            PortProtocol::Udp => RuleProtocol::Udp(opened.port),
        },
        profiles: NetworkProfiles::ALL,
        interface: None,
        program: None,
    };
    let now = blocking(move || {
        let host = host.as_ref();
        let old = port_rules(host, opened.protocol, opened.port)?;
        host.replace_firewall_rules(&old, &[rule])?;
        read(host)
    })
    .await?;
    tracing::info!(protocol = ?request.protocol, port = request.port, "port opened");
    service.publish(Event::FirewallChanged(now.clone()));
    Ok(now)
}

pub(crate) async fn close_port(
    service: &Service,
    request: ClosePort,
) -> Result<FirewallState, ErrorReply> {
    let host = service.host_handle();
    let (removed, now) = blocking(move || {
        let old = port_rules(host.as_ref(), request.protocol, request.port)?;
        if !old.is_empty() {
            host.replace_firewall_rules(&old, &[])?;
        }
        Ok((!old.is_empty(), read(host.as_ref())?))
    })
    .await?;
    if !removed {
        return Err(ErrorReply {
            code: "unknown_port".into(),
            detail: format!(
                "{:?} {} was not opened with MaTools",
                request.protocol, request.port
            ),
        });
    }
    tracing::info!(protocol = ?request.protocol, port = request.port, "port closed");
    service.publish(Event::FirewallChanged(now.clone()));
    Ok(now)
}

fn read(host: &dyn Host) -> io::Result<FirewallState> {
    let mut groups = Vec::new();
    for group in GROUPS {
        let (name, profiles) = windows_group(group);
        groups.push(GroupSwitch {
            group,
            enabled: host.rule_group_enabled(name, profiles)?,
        });
    }
    let mut open_ports: Vec<OpenPort> = host
        .firewall_rule_names()?
        .iter()
        .filter_map(|name| parse_rule_name(name))
        .collect();
    open_ports.sort_by(|a, b| (a.protocol, a.port, &a.name).cmp(&(b.protocol, b.port, &b.name)));
    open_ports.dedup();
    Ok(FirewallState { groups, open_ports })
}

/// The names of MaTools' rules for a port, whatever its label.
fn port_rules(host: &dyn Host, protocol: PortProtocol, port: u16) -> io::Result<Vec<String>> {
    let mut names: Vec<String> = host
        .firewall_rule_names()?
        .into_iter()
        .filter(|name| {
            parse_rule_name(name).is_some_and(|o| o.protocol == protocol && o.port == port)
        })
        .collect();
    names.dedup();
    Ok(names)
}

fn rule_name(port: &OpenPort) -> String {
    let protocol = match port.protocol {
        PortProtocol::Tcp => "TCP",
        PortProtocol::Udp => "UDP",
    };
    if port.name.is_empty() {
        format!("{OPEN_PREFIX}{protocol} {}", port.port)
    } else {
        format!("{OPEN_PREFIX}{protocol} {}: {}", port.port, port.name)
    }
}

fn parse_rule_name(name: &str) -> Option<OpenPort> {
    let rest = name.strip_prefix(OPEN_PREFIX)?;
    let (protocol, rest) = rest.split_once(' ')?;
    let protocol = match protocol {
        "TCP" => PortProtocol::Tcp,
        "UDP" => PortProtocol::Udp,
        _ => return None,
    };
    let (port, label) = match rest.split_once(": ") {
        Some((port, label)) => (port, label),
        None => (rest, ""),
    };
    Some(OpenPort {
        protocol,
        port: port.parse().ok().filter(|&p| p != 0)?,
        name: label.to_string(),
    })
}

async fn blocking<T: Send + 'static>(
    call: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> Result<T, ErrorReply> {
    tokio::task::spawn_blocking(call)
        .await
        .unwrap_or_else(|error| Err(io::Error::other(error)))
        .map_err(|error| {
            tracing::warn!(%error, "firewall change failed");
            ErrorReply {
                code: "firewall_failed".into(),
                detail: error.to_string(),
            }
        })
}
