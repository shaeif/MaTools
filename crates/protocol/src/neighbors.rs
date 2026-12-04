//! Neighbor Discovery: the devices on the other end of an adapter's link
//! (switches, phones, routers), as they announce themselves.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    Lldp,
    Cdp,
    Edp,
    Fdp,
    Mndp,
    Sonmp,
}

/// Listened to unless turned off.
pub const DEFAULT_PROTOCOLS: [Protocol; 4] = [
    Protocol::Lldp,
    Protocol::Cdp,
    Protocol::Mndp,
    Protocol::Sonmp,
];

/// One neighbor, merged from what it announced by each protocol.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Neighbor {
    pub id: String,
    /// The MAC address it announces from, `aa:bb:cc:dd:ee:ff`.
    pub mac: String,
    pub chassis: Option<String>,
    pub name: Option<String>,
    /// Its port this PC is connected to, short (`Gi1/0/12`).
    pub port: Option<String>,
    /// The same port in full (`GigabitEthernet1/0/12`).
    pub port_description: Option<String>,
    pub management: Vec<IpAddr>,
    pub native_vlan: Option<u16>,
    pub voice_vlan: Option<u16>,
    pub platform: Option<String>,
    pub software: Option<String>,
    pub capabilities: Vec<String>,
    pub full_duplex: Option<bool>,
    pub speed_mbps: Option<u32>,
    pub poe: Option<String>,
    pub location: Option<String>,
    /// The protocols it was heard by.
    pub protocols: Vec<Protocol>,
    /// Milliseconds since 1970.
    pub last_heard_ms: u64,
    pub expires_ms: u64,
}

/// Reply to the `neighbors.*` requests, and the
/// [`crate::Event::NeighborsChanged`] event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NeighborsState {
    /// Npcap is installed (needed for every protocol but MNDP).
    pub npcap: bool,
    pub listening: bool,
    /// The adapter listened on (or last listened on).
    pub adapter_id: Option<String>,
    /// The protocols listened to.
    pub protocols: Vec<Protocol>,
    /// In the order first heard.
    pub neighbors: Vec<Neighbor>,
    /// This PC announces itself by LLDP while listening (needs Npcap).
    pub announce: bool,
    /// Why listening stopped by itself, or what went wrong while listening.
    pub error: Option<String>,
}

/// `neighbors.start`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartRequest {
    pub adapter_id: String,
}

/// `neighbors.set_announce`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnounceRequest {
    pub on: bool,
}

/// `neighbors.set_protocols`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolsRequest {
    pub protocols: Vec<Protocol>,
}
