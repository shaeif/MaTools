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

/// How an adapter gets its IPv4 address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum AddressSettings {
    /// Automatic, from a DHCP server.
    Dhcp,
    /// A fixed address.
    Static {
        address: Ipv4Addr,
        prefix: u8,
        gateway: Option<Ipv4Addr>,
    },
}

/// [`crate::Request::IpConfigApply`]: change an adapter's address settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyRequest {
    pub adapter_id: String,
    pub address: AddressSettings,
    /// DNS servers typed in, in order; `None` for automatic (DHCP only).
    pub dns: Option<Vec<Ipv4Addr>>,
}

/// [`crate::Request::IpConfigAddAddress`]: add an extra fixed address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddAddressRequest {
    pub adapter_id: String,
    pub address: Ipv4Addr,
    pub prefix: u8,
}

/// [`crate::Request::IpConfigRemoveAddress`]: remove an extra address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoveAddressRequest {
    pub adapter_id: String,
    pub address: Ipv4Addr,
}

/// A request about one adapter, e.g. [`crate::Request::IpConfigRenew`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdapterRequest {
    pub adapter_id: String,
}

/// [`crate::Request::IpConfigCheckAddress`]: does another device already
/// answer on this address?
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckAddressRequest {
    pub adapter_id: String,
    pub address: Ipv4Addr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AddressCheck {
    Free,
    InUse,
    /// The address is outside the adapter's networks, so it can't be asked.
    NotChecked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckAddressReply {
    pub result: AddressCheck,
}

/// A saved, named set of address settings, shared by every user of the PC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preset {
    /// Stable while the Preset exists, e.g. `p3`.
    pub id: String,
    pub name: String,
    pub address: AddressSettings,
    /// As in [`ApplyRequest::dns`].
    pub dns: Option<Vec<Ipv4Addr>>,
}

/// The Presets, in the order they were saved. Reply to every Preset request
/// and the [`crate::Event::IpConfigPresetsChanged`] event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetsReply {
    pub presets: Vec<Preset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavePresetRequest {
    pub name: String,
    pub address: AddressSettings,
    pub dns: Option<Vec<Ipv4Addr>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenamePresetRequest {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeletePresetRequest {
    pub id: String,
}
