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
    /// Only traffic to this program; `None` for any.
    pub program: Option<RuleProgram>,
}

/// A program MaTools adds rules for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleProgram {
    /// This program, which runs the servers itself.
    MaTools,
    /// The iperf3 that comes with MaTools.
    Iperf3,
}

/// Which way the traffic a rule is about goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Inbound,
    Outbound,
}

/// A Windows Firewall rule in full, as Windows Firewall shows it. Text
/// fields hold Windows' own notation (`80,443`, `LocalSubnet`, `*`), empty
/// where the rule doesn't say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirewallRule {
    pub name: String,
    pub description: String,
    pub group: String,
    pub direction: Direction,
    pub allow: bool,
    pub enabled: bool,
    /// IP protocol number (1 ICMP, 6 TCP, 17 UDP); 256 for any.
    pub protocol: i32,
    pub local_ports: String,
    pub remote_ports: String,
    pub local_addresses: String,
    pub remote_addresses: String,
    pub program: String,
    pub service: String,
    pub profiles: NetworkProfiles,
}

/// Any protocol, in [`FirewallRule::protocol`].
pub const ANY_PROTOCOL: i32 = 256;

/// A change to one rule. A rule is found by everything it says except
/// whether it is enabled, as Windows lets several rules share a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FirewallRuleChange {
    Add(FirewallRule),
    /// Makes `from` say what `to` says.
    Update {
        from: Box<FirewallRule>,
        to: Box<FirewallRule>,
    },
    Enable(FirewallRule, bool),
    Remove(FirewallRule),
}

pub trait Firewall {
    /// Every rule on the PC, in the order Windows lists them.
    fn windows_firewall_rules(&self) -> io::Result<Vec<FirewallRule>>;

    /// Changes one rule; [`io::ErrorKind::NotFound`] if it isn't there.
    fn change_firewall_rule(&self, change: &FirewallRuleChange) -> io::Result<()>;

    /// The names of every firewall rule on the PC, in the order Windows lists
    /// them. A name appears once per rule, so it can repeat.
    fn firewall_rule_names(&self) -> io::Result<Vec<String>>;

    /// Removes every firewall rule with exactly this name. Removing a name
    /// that has no rules is not an error.
    fn remove_firewall_rules_named(&self, name: &str) -> io::Result<()>;

    /// Adds an enabled inbound rule that allows the traffic in.
    fn add_firewall_rule(&self, rule: &InboundRule) -> io::Result<()>;

    /// Removes every rule with one of the names in `remove`, then adds the
    /// rules in `add`, as one change (one prompt, where Windows asks).
    fn replace_firewall_rules(&self, remove: &[String], add: &[InboundRule]) -> io::Result<()> {
        remove
            .iter()
            .try_for_each(|name| self.remove_firewall_rules_named(name))?;
        add.iter().try_for_each(|rule| self.add_firewall_rule(rule))
    }

    /// Whether exactly these rules are there, enabled, and no others by
    /// their names. `false` when not sure.
    fn has_firewall_rules(&self, rules: &[InboundRule]) -> io::Result<bool>;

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
