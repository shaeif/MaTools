//! Wi-Fi: the connection, the networks around, and saved keys.

use std::io;

/// How a network authenticates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WifiSecurity {
    Open,
    Wep,
    WpaPersonal,
    WpaEnterprise,
    Wpa2Personal,
    Wpa2Enterprise,
    Wpa3Personal,
    Wpa3Enterprise,
    /// Open but encrypted (OWE).
    EnhancedOpen,
    Other,
}

/// The current connection.
#[derive(Debug, Clone, PartialEq)]
pub struct WifiLink {
    pub ssid: String,
    /// The saved profile it connected with (usually the SSID).
    pub profile: String,
    pub bssid: [u8; 6],
    /// 0–100.
    pub signal: u8,
    /// The receive rate, in kbps.
    pub rx_kbps: u32,
    pub security: WifiSecurity,
    /// The Wi-Fi generation (4 = 802.11n ... 7 = 802.11be), if 4 or later.
    pub generation: Option<u8>,
}

/// One access point heard in the last scan.
#[derive(Debug, Clone, PartialEq)]
pub struct WifiBss {
    /// Empty for a hidden network.
    pub ssid: String,
    pub bssid: [u8; 6],
    /// 0–100.
    pub signal: u8,
    pub frequency_mhz: u32,
    pub width_mhz: Option<u16>,
    /// `None` when Windows didn't list the network's security.
    pub security: Option<WifiSecurity>,
}

/// The PC's Wi-Fi adapter.
#[derive(Debug, Clone, PartialEq)]
pub struct WifiStatus {
    /// The adapter's description, e.g. "Intel(R) Wi-Fi 6 AX201 160MHz".
    pub adapter: String,
    /// `None` while not connected.
    pub link: Option<WifiLink>,
}

/// Uses the first Wi-Fi adapter. Each call blocks: call them off the async
/// runtime.
pub trait Wifi {
    /// `None` when the PC has no Wi-Fi adapter.
    fn wifi_status(&self) -> io::Result<Option<WifiStatus>>;

    /// The access points heard in the adapter's last scan.
    fn wifi_networks(&self) -> io::Result<Vec<WifiBss>>;

    /// Asks the adapter to scan again; results arrive within a few seconds.
    fn wifi_scan(&self) -> io::Result<()>;

    /// The key saved in a profile: `None` for a network without a shared
    /// key; `PermissionDenied` when Windows won't reveal it.
    fn wifi_key(&self, profile: &str) -> io::Result<Option<String>>;

    /// Leaves the current network.
    fn wifi_disconnect(&self) -> io::Result<()>;
}
