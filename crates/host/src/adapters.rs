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

/// The bytes an adapter has moved since Windows started counting (at
/// start-up, or when the adapter was reset).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ByteCounters {
    pub adapter_id: String,
    pub received: u64,
    pub sent: u64,
}

/// How an adapter gets its IPv4 address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressSettings {
    Dhcp,
    Static {
        address: Ipv4Interface,
        gateway: Option<Ipv4Addr>,
    },
}

/// Where an adapter's DNS servers come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DnsSettings {
    /// From DHCP.
    Automatic,
    /// Typed in, in order; may be empty.
    Manual(Vec<Ipv4Addr>),
}

/// An adapter's IPv4 address and DNS settings, as set by IP Config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ipv4Settings {
    pub address: AddressSettings,
    pub dns: DnsSettings,
}

/// Adapter calls block (some for seconds): call them off the async runtime.
/// An unknown `adapter_id` is an [`io::ErrorKind::NotFound`] error.
pub trait Adapters {
    /// The PC's network adapters (not loopback or tunnels), in the order
    /// Windows lists them.
    fn adapters(&self) -> io::Result<Vec<Adapter>>;

    /// Changes an adapter's IPv4 address and DNS settings.
    fn set_ipv4(&self, adapter_id: &str, settings: &Ipv4Settings) -> io::Result<()>;

    /// Adds another fixed address to an adapter with a fixed main address.
    /// It stays after a restart.
    fn add_ipv4_address(&self, adapter_id: &str, address: Ipv4Interface) -> io::Result<()>;

    /// Removes one of an adapter's fixed addresses.
    fn remove_ipv4_address(&self, adapter_id: &str, address: Ipv4Addr) -> io::Result<()>;

    /// Removes several of an adapter's fixed addresses, as one change.
    fn remove_ipv4_addresses(&self, adapter_id: &str, addresses: &[Ipv4Addr]) -> io::Result<()> {
        addresses
            .iter()
            .try_for_each(|&address| self.remove_ipv4_address(adapter_id, address))
    }

    /// Gives the adapter's DHCP lease back; it has no address until renewed.
    fn release_lease(&self, adapter_id: &str) -> io::Result<()>;

    /// Asks the DHCP server for a new lease for the adapter.
    fn renew_lease(&self, adapter_id: &str) -> io::Result<()>;

    /// Releases and renews the lease of each of these adapters, going on
    /// after a failure: how each went, in the same order.
    fn new_leases(&self, adapter_ids: &[String]) -> Vec<io::Result<()>> {
        adapter_ids
            .iter()
            .map(|id| {
                self.release_lease(id)?;
                self.renew_lease(id)
            })
            .collect()
    }

    /// Every adapter's byte counters, in the order of [`Adapters::adapters`].
    fn byte_counters(&self) -> io::Result<Vec<ByteCounters>>;

    /// Whether a device answers ARP for `address` on the adapter's network.
    fn address_answers(&self, adapter_id: &str, address: Ipv4Addr) -> io::Result<bool>;

    /// This PC's name, as other devices see it (e.g. `LAB-PC`).
    fn computer_name(&self) -> io::Result<String>;
}
