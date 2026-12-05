//! Windows Firewall rules.
//!
//! Rules are identified by their name as shown in Windows Firewall. MaTools
//! names every rule it creates "MaTools – …".

use std::io;

/// The Network profiles a rule applies to (Windows' Domain, Private and
/// Public network types).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NetworkProfiles {
    pub domain: bool,
    pub private: bool,
    pub public: bool,
}

impl NetworkProfiles {
    pub const ALL: NetworkProfiles = NetworkProfiles {
        domain: true,
        private: true,
        public: true,
    };

    pub fn any(self) -> bool {
        self.domain || self.private || self.public
    }

    pub fn union(self, other: NetworkProfiles) -> NetworkProfiles {
        NetworkProfiles {
            domain: self.domain || other.domain,
            private: self.private || other.private,
            public: self.public || other.public,
        }
    }
}

/// What an inbound rule lets in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleProtocol {
    /// ICMPv4 echo requests (ping).
    IcmpV4Echo,
    /// ICMPv6 echo requests (ping).
    IcmpV6Echo,
    /// UDP to this local port.
    Udp(u16),
    /// TCP to this local port.
    Tcp(u16),
    /// TCP to a local port from the first to the last, both included.
    TcpRange(u16, u16),
}

/// An inbound rule that allows traffic in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboundRule {
    /// "MaTools – …"
    pub name: String,
    pub description: String,
    pub protocol: RuleProtocol,
    pub profiles: NetworkProfiles,
    /// Only traffic arriving on this network adapter (its Windows name, e.g.
    /// "Ethernet"), to any of its addresses, broadcasts included; `None` for
    /// every adapter.
    pub interface: Option<String>,
}

pub trait Firewall {
    /// The names of every firewall rule on the PC, in the order Windows lists
    /// them. A name appears once per rule, so it can repeat.
    fn firewall_rule_names(&self) -> io::Result<Vec<String>>;

    /// Removes every firewall rule with exactly this name. Removing a name
    /// that has no rules is not an error.
    fn remove_firewall_rules_named(&self, name: &str) -> io::Result<()>;

    /// Adds an enabled inbound rule that allows the traffic in.
    fn add_firewall_rule(&self, rule: &InboundRule) -> io::Result<()>;

    /// The Network profiles the rules with this name cover together, or
    /// `None` if there are no such rules.
    fn firewall_rule_profiles(&self, name: &str) -> io::Result<Option<NetworkProfiles>>;

    /// Whether a group of Windows' own rules (by its group name, e.g.
    /// `@FirewallAPI.dll,-28752` for Remote Desktop) is enabled on every
    /// one of these profiles.
    fn rule_group_enabled(&self, group: &str, profiles: NetworkProfiles) -> io::Result<bool>;

    /// Enables or disables a group of Windows' own rules on these profiles.
    fn enable_rule_group(
        &self,
        group: &str,
        profiles: NetworkProfiles,
        enabled: bool,
    ) -> io::Result<()>;
}
