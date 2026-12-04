//! Internet Sharing: one adapter's internet shared with the devices on
//! another, through Windows' own Internet Connection Sharing.

use std::net::Ipv4Addr;

use serde::{Deserialize, Serialize};

/// The address Windows gives the adapter it shares to.
pub const SHARED_ADDRESS: Ipv4Addr = Ipv4Addr::new(192, 168, 137, 1);

/// Reply to the `sharing.*` requests, and the
/// [`crate::Event::SharingChanged`] event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharingState {
    pub on: bool,
    /// The adapter whose internet is shared, while on.
    pub from: Option<String>,
    /// The adapter the devices are on, while on.
    pub to: Option<String>,
    /// The shared-to adapter's address, while on.
    pub address: Option<Ipv4Addr>,
    /// Devices heard on the shared-to adapter lately.
    pub devices: u32,
    /// The DHCP Server is paused for sharing, and starts again when
    /// sharing is turned off.
    pub dhcp_paused: bool,
}

/// `sharing.start`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartRequest {
    pub from: String,
    pub to: String,
}
