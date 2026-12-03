//! IP Config: the PC's adapters and their IPv4 settings. Mirrored by
//! `app/src/widgets/ip-config/types.ts`.

use std::net::Ipv4Addr;

use serde::{Deserialize, Serialize};

/// One IPv4 address with its prefix length (24 for 255.255.255.0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ipv4Interface {
    pub address: Ipv4Addr,
    pub prefix: u8,
}

/// A network adapter and how it is set up now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Adapter {
    pub id: String,
    /// e.g. `Ethernet`, `Wi-Fi`.
    pub name: String,
    /// The hardware, e.g. `Intel(R) Wi-Fi 6 AX201`.
    pub description: String,
    /// Has a working link (cable plugged in, Wi-Fi joined).
    pub connected: bool,
    pub speed_bps: Option<u64>,
    pub mac: Option<String>,
    /// Gets its address from DHCP.
    pub dhcp: bool,
    /// The main address first.
    pub addresses: Vec<Ipv4Interface>,
    pub gateway: Option<Ipv4Addr>,
    pub dns: Vec<Ipv4Addr>,
    /// DNS servers come from DHCP.
    pub dns_automatic: bool,
}

/// Reply to [`crate::Request::IpConfigAdapters`], and the
/// [`crate::Event::IpConfigAdaptersChanged`] event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdaptersReply {
    pub adapters: Vec<Adapter>,
}
