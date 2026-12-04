//! IP Scanner: finding the devices in a range of addresses.
//! Mirrored by `app/src/widgets/scanner/scanner.ts`.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

/// Ports tried when a device doesn't answer ping (and listed when open).
pub const DEFAULT_PORTS: &[u16] = &[21, 22, 23, 80, 139, 443, 445, 554, 3389, 8080, 9100];
/// Addresses checked at once, unless chosen.
pub const DEFAULT_CONCURRENCY: u32 = 64;
/// The most addresses that didn't answer kept for showing.
pub const MAX_UNANSWERED: usize = 4096;
/// The most addresses checked at once.
pub const MAX_CONCURRENCY: u32 = 1024;

/// What to scan and how. The request to start a scan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanSettings {
    /// Addresses, ranges and CIDR blocks as typed, e.g.
    /// `192.168.1.0/24, 10.0.0.1-50`.
    pub target: String,
    /// TCP ports tried on each address.
    pub ports: Vec<u16>,
    /// How many addresses are checked at once (1 to [`MAX_CONCURRENCY`]).
    pub concurrency: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FoundBy {
    /// It answered ping.
    Ping,
    /// It didn't answer ping but a port accepted a connection.
    Tcp,
}

/// A device that answered.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub address: IpAddr,
    /// `AA-BB-CC-DD-EE-FF`, when the PC learned it (same network only).
    pub mac: Option<String>,
    /// How long the answer took, in milliseconds: the ping's, else the
    /// fastest connection's.
    pub response_ms: f64,
    pub found_by: FoundBy,
    /// The chosen ports that accepted a connection, lowest first.
    pub open_ports: Vec<u16>,
    /// From reverse DNS, else NetBIOS.
    #[serde(default)]
    pub hostname: Option<String>,
    /// Who made its network card, from the MAC.
    #[serde(default)]
    pub vendor: Option<String>,
    /// The title of its web page, when a web port is open.
    #[serde(default)]
    pub web_title: Option<String>,
    /// Other MACs that answered for this address during the scan: an IP
    /// address conflict.
    #[serde(default)]
    pub other_macs: Vec<String>,
}

/// Open ports whose web page title is read: plain HTTP ones, then HTTPS.
pub const WEB_PORTS: &[(u16, bool)] = &[
    (80, false),
    (443, true),
    (8080, false),
    (8443, true),
    (8000, false),
    (8008, false),
    (8081, false),
    (8888, false),
    (4443, true),
];

/// How far a scan has got. The [`crate::Event::ScannerProgress`] event.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanProgress {
    /// Addresses checked so far.
    pub checked: u128,
    /// Addresses in the target (an IPv6 block can be up to 2^128).
    pub total: u128,
    pub found: u64,
}

/// The scanner's state. Reply to the scanner requests and the
/// [`crate::Event::ScannerChanged`] event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScanState {
    pub running: bool,
    /// The settings of the last scan; `None` before the first.
    pub settings: Option<ScanSettings>,
    pub progress: ScanProgress,
    /// Devices found by the last (or running) scan, in address order.
    pub devices: Vec<Device>,
    /// Addresses checked that didn't answer, in address order: the first
    /// [`MAX_UNANSWERED`] only.
    #[serde(default)]
    pub unanswered: Vec<IpAddr>,
    /// More addresses didn't answer than are listed.
    #[serde(default)]
    pub unanswered_capped: bool,
    /// When the last scan started and ended, in milliseconds since 1970.
    pub started_at: Option<u64>,
    pub finished_at: Option<u64>,
    /// The last scan was stopped before checking every address.
    pub stopped: bool,
}
