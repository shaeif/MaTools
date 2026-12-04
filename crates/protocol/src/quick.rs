//! Quick Actions: one-click network fixes.
//! Mirrored by `app/src/widgets/quick/quick.ts`.

use serde::{Deserialize, Serialize};

/// A network fix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fix {
    /// Empty the DNS cache.
    FlushDns,
    /// Release and renew every connected DHCP adapter's address.
    RenewDhcp,
    /// Forget every MAC address learned through ARP.
    ClearArp,
    /// Reset Winsock and TCP/IP; needs a restart.
    ResetNetwork,
}

/// The request to run a fix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixRequest {
    pub fix: Fix,
}

/// A fix that worked. Reply to `quick.fix`; a fix that failed is an error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixReply {
    pub fix: Fix,
    /// For [`Fix::RenewDhcp`]: the adapters renewed, by name.
    pub adapters: Vec<String>,
    /// The PC must restart for the fix to take effect.
    pub restart_needed: bool,
}
