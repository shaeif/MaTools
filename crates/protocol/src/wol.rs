//! Wake-on-LAN: saved devices, shared by everyone on the PC, and waking
//! them. Mirrored by `app/src/widgets/wol/wol.ts`.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

/// The port magic packets go to unless another is chosen.
pub const DEFAULT_PORT: u16 = 9;

/// A saved device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WolDevice {
    /// Counts up from 1; kept with the saved devices.
    pub id: u64,
    pub name: String,
    /// `AA-BB-CC-DD-EE-FF`.
    pub mac: String,
    /// Where the magic packet is sent: usually the subnet's broadcast
    /// address.
    pub address: IpAddr,
    pub port: u16,
    /// When it was last woken, in milliseconds since 1970.
    pub last_woken_at: Option<u64>,
}

/// The request to save a device: a new one, or a change to the one with
/// this `id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveDevice {
    #[serde(default)]
    pub id: Option<u64>,
    pub name: String,
    /// As typed: dashes, colons, dots or none.
    pub mac: String,
    pub address: IpAddr,
    pub port: u16,
}

/// The request to forget a saved device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoveDevice {
    pub id: u64,
}

/// The request to send a magic packet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wake {
    /// As typed: dashes, colons, dots or none.
    pub mac: String,
    pub address: IpAddr,
    pub port: u16,
}

/// The saved devices. Reply to the Wake-on-LAN requests and the
/// [`crate::Event::WolChanged`] event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WolState {
    /// In the order saved.
    pub devices: Vec<WolDevice>,
}
