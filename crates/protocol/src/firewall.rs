//! Windows Firewall settings MaTools manages: Allow ping (mirrored by
//! `app/src/widgets/toolbox/ping.ts`), and Quick Actions' switches for
//! Windows' own rule groups and opened ports (mirrored by
//! `app/src/widgets/quick/firewall.ts`).

use serde::{Deserialize, Serialize};

/// Windows' network types a firewall rule applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkProfiles {
    pub domain: bool,
    pub private: bool,
    pub public: bool,
}

/// Whether this PC answers pings, and on which Network profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PingSettings {
    /// MaTools' ping rules are in place.
    pub allowed: bool,
    /// Where pings are answered when allowed: what the rules cover, or the
    /// last choice while blocked.
    pub profiles: NetworkProfiles,
    /// Answer ICMPv6 pings too.
    pub ipv6: bool,
}

/// A group of Windows' own firewall rules that Quick Actions switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleGroup {
    /// TCP 3389, on Domain and Private networks.
    RemoteDesktop,
    /// File and printer sharing, on Private networks.
    FileSharing,
    /// Network discovery, on Private networks.
    NetworkDiscovery,
}

/// Whether a rule group is enabled. Also the request to switch one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupSwitch {
    pub group: RuleGroup,
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortProtocol {
    Tcp,
    Udp,
}

/// A port let in through the firewall by MaTools. Also the request to open
/// one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenPort {
    pub protocol: PortProtocol,
    pub port: u16,
    /// What it is for, e.g. `Web test`; may be empty.
    pub name: String,
}

/// The request to close a port opened through MaTools.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClosePort {
    pub protocol: PortProtocol,
    pub port: u16,
}

/// The longest name an opened port may have.
pub const MAX_PORT_NAME: usize = 40;

/// Quick Actions' firewall switches and opened ports. Reply to the
/// `firewall.state`, `set_group`, `open_port` and `close_port` requests and
/// the [`crate::Event::FirewallChanged`] event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirewallState {
    /// One per [`RuleGroup`], in the order above.
    pub groups: Vec<GroupSwitch>,
    /// By protocol, then port.
    pub open_ports: Vec<OpenPort>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleDirection {
    Inbound,
    Outbound,
}

/// A Windows Firewall rule. Ports and addresses are in Windows' notation
/// (`80,443`, `5000-5010`, `LocalSubnet`, `192.168.1.0/24`); `*` or empty
/// for any.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub name: String,
    pub description: String,
    /// Windows' own notation for the group the rule belongs to. Rules that
    /// came with Windows have one that starts with `@`: they can only be
    /// switched on and off.
    pub group: String,
    pub direction: RuleDirection,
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

impl Rule {
    /// Whether the rule came with Windows (or an app package).
    pub fn built_in(&self) -> bool {
        self.group.starts_with('@')
    }
}

/// Every rule on the PC. Reply to the requests about rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RulesReply {
    pub rules: Vec<Rule>,
    /// The names of rules kept for MaTools' servers that aren't running.
    #[serde(default)]
    pub idle: Vec<String>,
}

/// Makes the rule `from` say what `to` says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateRuleRequest {
    pub from: Rule,
    pub to: Rule,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnableRuleRequest {
    pub rule: Rule,
    pub enabled: bool,
}
