//! Ping & Traceroute: pinging several targets continuously.
//! Mirrored by `app/src/widgets/ping/ping.ts`.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

/// The interval used until one is chosen.
pub const DEFAULT_INTERVAL_MS: u32 = 1000;
/// The shortest and longest intervals allowed.
pub const MIN_INTERVAL_MS: u32 = 100;
pub const MAX_INTERVAL_MS: u32 = 60_000;
/// Replies kept per target for the graph.
pub const HISTORY: usize = 60;

/// The request to add a target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddTarget {
    /// An IP address or a host name.
    pub target: String,
}

/// The request to remove a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoveTarget {
    pub id: u64,
}

/// The request to change how often every target is pinged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetInterval {
    pub interval_ms: u32,
}

/// The request to stop or restart pinging every target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetRunning {
    pub running: bool,
}

/// One target and how it has answered.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PingTarget {
    /// Counts up from 1 while the service runs.
    pub id: u64,
    /// As typed: an address or a host name.
    pub target: String,
    /// The address pinged.
    pub address: IpAddr,
    pub sent: u64,
    pub received: u64,
    /// The last reply's time; `None` if the last ping got no answer (or
    /// none was sent yet).
    pub last_ms: Option<f64>,
    /// The average of every reply's time.
    pub average_ms: Option<f64>,
    /// The latest pings, oldest first: a reply's time, or `None` for no
    /// answer. At most [`HISTORY`].
    pub history: Vec<Option<f64>>,
    /// When pinging started, in milliseconds since 1970.
    pub started_at: u64,
}

/// Every target and how they are pinged. Reply to the ping requests and
/// the [`crate::Event::PingChanged`] event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PingState {
    /// Pinging now (Stop all pauses every target).
    pub running: bool,
    pub interval_ms: u32,
    /// In the order added.
    pub targets: Vec<PingTarget>,
}
