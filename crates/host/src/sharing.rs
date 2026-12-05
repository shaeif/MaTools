//! Internet Sharing (Windows' ICS): one adapter's internet shared with the
//! devices on another. Windows gives the shared-to adapter an address of
//! its choosing (on a /24; [`SHARED_ADDRESS`] unless told otherwise) and
//! runs its own DHCP there while sharing is on.

use std::io;
use std::net::Ipv4Addr;

/// The address Windows gives the adapter it shares to, by default.
pub const SHARED_ADDRESS: Ipv4Addr = Ipv4Addr::new(192, 168, 137, 1);

/// Which adapters share, by adapter id; both `None` while sharing is off.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SharingStatus {
    /// The adapter whose internet is shared.
    pub from: Option<String>,
    /// The adapter the devices are on.
    pub to: Option<String>,
}

/// Sharing calls block: call them off the async runtime. Changes need
/// administrator rights.
pub trait Sharing {
    fn sharing_status(&self) -> io::Result<SharingStatus>;

    /// Shares `from`'s internet with the devices on `to`, ending any other
    /// sharing first (Windows shares one pair at a time). Windows sets `to`
    /// to `address`/24 and hands out the rest of that /24.
    fn share(&self, from: &str, to: &str, address: Ipv4Addr) -> io::Result<()>;

    fn stop_sharing(&self) -> io::Result<()>;

    /// The IPv4 neighbors the adapter has heard from lately (its ARP
    /// table, without broadcast and multicast entries).
    fn ipv4_neighbors(&self, adapter_id: &str) -> io::Result<Vec<Ipv4Addr>>;
}
