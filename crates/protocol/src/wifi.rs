//! Wi-Fi: the current connection, the networks around and the saved
//! password. Mirrored by `app/src/widgets/wifi/wifi.ts`.

use serde::{Deserialize, Serialize};

/// How often the service looks at the connection for changes.
pub const WATCH_EVERY_MS: u64 = 5000;
/// How long a scan is given to hear the networks around.
pub const SCAN_MS: u64 = 4000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Security {
    Open,
    Wep,
    WpaPersonal,
    WpaEnterprise,
    Wpa2Personal,
    Wpa2Enterprise,
    Wpa3Personal,
    Wpa3Enterprise,
    EnhancedOpen,
    Other,
}

/// The network the PC is connected to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Connection {
    pub ssid: String,
    /// 0–100.
    pub signal: u8,
    /// `None` when the access point wasn't in the last scan.
    pub frequency_mhz: Option<u32>,
    pub channel: Option<u16>,
    pub width_mhz: Option<u16>,
    pub link_mbps: u32,
    pub security: Security,
    /// The Wi-Fi generation: 4 (802.11n) to 7 (802.11be).
    pub generation: Option<u8>,
}

/// A network heard nearby: its strongest access point on one band.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Network {
    /// Empty for a hidden network.
    pub ssid: String,
    /// 0–100.
    pub signal: u8,
    pub frequency_mhz: u32,
    pub channel: u16,
    pub security: Option<Security>,
    /// The PC is connected to it.
    pub connected: bool,
}

/// Reply to `wifi.state`, `wifi.scan` and `wifi.disconnect`, and the
/// [`crate::Event::WifiChanged`] event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WifiState {
    /// The Wi-Fi adapter's name; `None` when the PC has none.
    pub adapter: Option<String>,
    pub connection: Option<Connection>,
    /// The connected network first, then strongest first.
    pub networks: Vec<Network>,
}

/// Reply to `wifi.password`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PasswordReply {
    pub ssid: String,
    /// `None` for a network without a password (open or enterprise).
    pub password: Option<String>,
}
