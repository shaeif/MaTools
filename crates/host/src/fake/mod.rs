//! The in-memory fake host used by tests.
//!
//! One file per area, each adding fields to [`FakeHost`]'s state, the trait
//! implementation, and the methods tests use to set the scene (`set_...`,
//! `advance`) and to read what the service did (`recorded_...`).

mod adapters;
mod clock;
mod files;
mod firewall;
mod fixes;
mod frames;
mod hosts_file;
mod iperf;
mod listeners;
mod probes;
mod routing;
mod sharing;
mod sockets;
mod storage;
mod wifi;

pub use iperf::IperfScript;
pub use sockets::SentDatagram;

use std::sync::Mutex;
use std::time::{Duration, SystemTime};

/// A pretend PC. Starts at [`FakeHost::start_time`] with nothing configured.
#[derive(Debug)]
pub struct FakeHost {
    state: Mutex<State>,
    /// Apart from `state`: bound sockets hold on to it.
    udp: std::sync::Arc<Mutex<sockets::Udp>>,
    /// Apart from `state`: listeners hold on to it.
    tcp: std::sync::Arc<Mutex<sockets::Tcp>>,
    /// Apart from `state`: files being written hold on to it.
    files: std::sync::Arc<Mutex<files::Store>>,
    /// Apart from `state`: probes wait while holding none of it.
    network: Mutex<probes::Network>,
}

#[derive(Debug)]
struct State {
    now: SystemTime,
    utc_offset_seconds: i32,
    adapters: Vec<crate::adapters::Adapter>,
    computer_name: String,
    ipv4_changes: Vec<(String, crate::adapters::Ipv4Settings)>,
    renewals: Vec<String>,
    releases: Vec<String>,
    /// Bytes received and sent by adapter id.
    counters: std::collections::HashMap<String, (u64, u64)>,
    /// Operations that fail, by name (see `set_failing`).
    failing: Vec<String>,
    fixes: Vec<String>,
    /// Addresses another device answers on.
    answering: Vec<std::net::Ipv4Addr>,
    /// Stored documents by name.
    documents: std::collections::HashMap<String, String>,
    /// The firewall rules on the PC: name and Network profiles, one per rule.
    firewall_rules: Vec<(String, crate::firewall::NetworkProfiles)>,
    firewall_rule_removals: Vec<String>,
    firewall_rule_additions: Vec<crate::firewall::InboundRule>,
    listeners: Vec<crate::listeners::Listener>,
    /// Windows' rule groups and the profiles each is enabled on.
    rule_groups: std::collections::HashMap<String, crate::firewall::NetworkProfiles>,
    rule_group_changes: Vec<(String, crate::firewall::NetworkProfiles, bool)>,
    radio: wifi::Radio,
    hosts: hosts_file::Hosts,
    iperf: iperf::Iperf3,
    ics: sharing::Ics,
    link: frames::Link,
    /// Every rule in full, apart from the names above.
    full_rules: Vec<crate::firewall::FirewallRule>,
    routing: routing::Table,
    /// Whether Windows asks the user before each change.
    asks: bool,
    /// The user answers No when asked.
    declining: bool,
    /// How many changes Windows would have asked about.
    prompts: usize,
}

impl FakeHost {
    /// The fake clock's starting time: 2026-01-01T00:00:00Z.
    pub fn start_time() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_767_225_600)
    }

    pub fn new() -> Self {
        FakeHost {
            state: Mutex::new(State {
                now: Self::start_time(),
                utc_offset_seconds: 0,
                adapters: Vec::new(),
                computer_name: "LAB-PC".into(),
                ipv4_changes: Vec::new(),
                renewals: Vec::new(),
                releases: Vec::new(),
                counters: Default::default(),
                failing: Vec::new(),
                fixes: Vec::new(),
                answering: Vec::new(),
                documents: Default::default(),
                firewall_rules: Vec::new(),
                firewall_rule_removals: Vec::new(),
                firewall_rule_additions: Vec::new(),
                listeners: Vec::new(),
                rule_groups: Default::default(),
                rule_group_changes: Vec::new(),
                radio: Default::default(),
                hosts: Default::default(),
                iperf: Default::default(),
                ics: Default::default(),
                link: Default::default(),
                full_rules: Vec::new(),
                routing: Default::default(),
                asks: false,
                declining: false,
                prompts: 0,
            }),
            udp: Default::default(),
            tcp: Default::default(),
            files: Default::default(),
            network: Default::default(),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().expect("fake host state poisoned")
    }
}

impl Default for FakeHost {
    fn default() -> Self {
        Self::new()
    }
}
