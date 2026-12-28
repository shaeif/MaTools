//! Allow ping: inbound ICMP echo rules named "MaTools – Allow ping (…)".
//! The rules say whether ping is allowed and where; the last choice of
//! profiles is kept in the `ping` document for while it is blocked.

use std::io;

use matools_host::Host;
use matools_host::firewall::{InboundRule, NetworkProfiles as HostProfiles, RuleProtocol};
use matools_protocol::firewall::{NetworkProfiles, PingSettings};
use matools_protocol::{ErrorReply, Event};
use serde::{Deserialize, Serialize};

use crate::Service;

pub(crate) const IPV4_RULE: &str = "MaTools – Allow ping (IPv4)";
pub(crate) const IPV6_RULE: &str = "MaTools – Allow ping (IPv6)";
const DOCUMENT: &str = "ping";

/// The `ping` document: where to answer pings once allowed.
#[derive(Serialize, Deserialize)]
struct Choice {
    version: u32,
    profiles: NetworkProfiles,
    ipv6: bool,
}

/// Domain and Private networks, IPv4 and IPv6: as in the design.
const FIRST_CHOICE: Choice = Choice {
    version: 1,
    profiles: NetworkProfiles {
        domain: true,
        private: true,
        public: false,
    },
    ipv6: true,
};

pub(crate) async fn get(service: &Service) -> Result<PingSettings, ErrorReply> {
    let host = service.host_handle();
    blocking(move || read(host.as_ref())).await
}

pub(crate) async fn set(
    service: &Service,
    wanted: PingSettings,
) -> Result<PingSettings, ErrorReply> {
    let profiles = wanted.profiles;
    if wanted.allowed && !(profiles.domain || profiles.private || profiles.public) {
        return Err(ErrorReply {
            code: "no_profiles".into(),
            detail: "pick at least one Network profile".into(),
        });
    }
    let host = service.host_handle();
    let now = blocking(move || {
        let host = host.as_ref();
        let mut rules = Vec::new();
        if wanted.allowed {
            rules.push(rule(IPV4_RULE, RuleProtocol::IcmpV4Echo, profiles));
            if wanted.ipv6 {
                rules.push(rule(IPV6_RULE, RuleProtocol::IcmpV6Echo, profiles));
            }
        }
        host.replace_firewall_rules(&[IPV4_RULE.into(), IPV6_RULE.into()], &rules)?;
        let choice = Choice {
            version: 1,
            profiles,
            ipv6: wanted.ipv6,
        };
        let document = serde_json::to_string_pretty(&choice).expect("ping choice serialises");
        if let Err(error) = host.save(DOCUMENT, &document) {
            tracing::warn!(%error, "could not remember the ping choice");
        }
        read(host)
    })
    .await?;
    tracing::info!(allowed = now.allowed, profiles = ?now.profiles, ipv6 = now.ipv6, "ping settings changed");
    service.publish(Event::FirewallPingChanged(now));
    Ok(now)
}

fn read(host: &dyn Host) -> io::Result<PingSettings> {
    let v4 = host.firewall_rule_profiles(IPV4_RULE)?;
    let v6 = host.firewall_rule_profiles(IPV6_RULE)?;
    if let Some(profiles) = v4.into_iter().chain(v6).reduce(HostProfiles::union) {
        return Ok(PingSettings {
            allowed: true,
            profiles: NetworkProfiles {
                domain: profiles.domain,
                private: profiles.private,
                public: profiles.public,
            },
            ipv6: v6.is_some(),
        });
    }
    let choice = match host.load(DOCUMENT) {
        Ok(Some(document)) => serde_json::from_str(&document).unwrap_or(FIRST_CHOICE),
        _ => FIRST_CHOICE,
    };
    Ok(PingSettings {
        allowed: false,
        profiles: choice.profiles,
        ipv6: choice.ipv6,
    })
}

fn rule(name: &str, protocol: RuleProtocol, profiles: NetworkProfiles) -> InboundRule {
    InboundRule {
        name: name.into(),
        description: "Added by MaTools so this PC answers pings. Turn off Allow ping in the \
                      Network Toolbox to remove it."
            .into(),
        protocol,
        profiles: HostProfiles {
            domain: profiles.domain,
            private: profiles.private,
            public: profiles.public,
        },
        interface: None,
        program: None,
    }
}

/// Firewall calls go through COM and can be slow: run them off the runtime.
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
