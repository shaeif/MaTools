//! Network adapters and their IPv4 configuration.

use std::io;
use std::net::Ipv4Addr;

/// Whether an adapter has a working link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkStatus {
    Up,
    /// No cable, no Wi-Fi network, or turned off.
    Down,
}

/// One IPv4 address on an adapter, with its prefix length (24 for
/// 255.255.255.0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ipv4Interface {
    pub address: Ipv4Addr,
    pub prefix: u8,
}

/// A network adapter as Windows reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adapter {
    /// Stable identifier, e.g. Windows' `{GUID}` adapter name.
    pub id: String,
    /// The name the user sees, e.g. `Ethernet`, `Wi-Fi`.
    pub name: String,
    /// The hardware, e.g. `Intel(R) Ethernet Connection I219-V`.
    pub description: String,
    pub status: LinkStatus,
    /// Link speed in bits per second, when there is a link.
    pub speed_bps: Option<u64>,
    /// `AA-BB-CC-DD-EE-FF`, if the adapter has one.
    pub mac: Option<String>,
    /// Gets its IPv4 address from DHCP.
    pub dhcp: bool,
    /// IPv4 addresses, the main one first.
    pub addresses: Vec<Ipv4Interface>,
    pub gateway: Option<Ipv4Addr>,
    /// DNS servers in use, in order.
    pub dns: Vec<Ipv4Addr>,
    /// DNS servers come from DHCP (not typed in by hand).
    pub dns_automatic: bool,
}

pub trait Adapters {
    /// The PC's network adapters (not loopback or tunnels), in the order
    /// Windows lists them.
    fn adapters(&self) -> io::Result<Vec<Adapter>>;
}
