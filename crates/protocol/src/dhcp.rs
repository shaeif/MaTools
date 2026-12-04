//! DHCP Server: serving addresses on one interface. Mirrored by
//! `app/src/widgets/dhcp/dhcp.ts`.

use std::net::Ipv4Addr;

use serde::{Deserialize, Serialize};

/// What the server hands out, as set on the Settings tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DhcpSettings {
    /// The adapter served on.
    pub adapter_id: String,
    pub pool_start: Ipv4Addr,
    pub pool_end: Ipv4Addr,
    /// The subnet mask, as a prefix length (24 for 255.255.255.0).
    pub prefix: u8,
    pub lease_seconds: u32,
    /// Option 3.
    pub router: Option<Ipv4Addr>,
    /// Option 6, in order.
    pub dns: Vec<Ipv4Addr>,
    /// Option 15.
    pub domain: Option<String>,
    /// Option 44.
    pub wins: Option<Ipv4Addr>,
    /// Options added on the Options tab, sent after the ones above.
    #[serde(default)]
    pub options: Vec<DhcpOption>,
    /// Addresses pinned to devices.
    #[serde(default)]
    pub reservations: Vec<Reservation>,
    /// Answer only devices with a reservation.
    #[serde(default)]
    pub reserved_only: bool,
    /// Refuse (NAK) requests for addresses the server can't give, or from
    /// clients it has no lease for, instead of staying silent.
    #[serde(default)]
    pub authoritative: bool,
}

/// An address pinned to a device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reservation {
    /// `AA-BB-CC-DD-EE-FF`
    pub mac: String,
    pub address: Ipv4Addr,
    /// The device's name, as its lease gave it.
    #[serde(default)]
    pub name: Option<String>,
}

/// A client's address, as the Leases tab shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaseInfo {
    /// `AA-BB-CC-DD-EE-FF`
    pub mac: String,
    pub address: Ipv4Addr,
    pub hostname: Option<String>,
    /// When it runs out, in milliseconds since 1970.
    pub expires_at: u64,
    /// The address is reserved for this device.
    pub reserved: bool,
}

/// Reply to `dhcp.leases`: the leases in use, by address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeasesReply {
    pub leases: Vec<LeaseInfo>,
}

/// An option added on the Options tab: its code and its value as typed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DhcpOption {
    pub code: u8,
    pub kind: OptionKind,
    pub value: String,
}

/// How an added option's value is typed and sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OptionKind {
    /// IPv4 addresses separated by commas.
    Addresses,
    /// Text.
    Text,
    /// Domain names (option 119).
    Domains,
    /// Classless static routes like `10.1.0.0/16 192.168.50.1` (option 121).
    Routes,
    /// Raw bytes in hex.
    Hex,
}

/// The server's state. Reply to every DHCP request and the
/// [`crate::Event::DhcpChanged`] event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DhcpState {
    pub running: bool,
    /// The saved settings; `None` until first saved.
    pub settings: Option<DhcpSettings>,
    /// This PC's address the server answers from, while running.
    pub address: Option<Ipv4Addr>,
    /// Leases granted and not yet run out.
    pub active_leases: u32,
    /// A Foreign DHCP server that answered the check before the last start,
    /// so the server did not start. Cleared when it starts or stops.
    #[serde(default)]
    pub foreign_server: Option<Ipv4Addr>,
    /// The device most recently given an address, while its lease lasts.
    #[serde(default)]
    pub last_client: Option<LeaseInfo>,
}
