//! Traffic: each adapter's download and upload speed, sampled every
//! second, and today's totals. Mirrored by `app/src/widgets/traffic/traffic.ts`.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

/// How often the adapters are sampled.
pub const SAMPLE_EVERY_MS: u64 = 1000;
/// Samples kept for the graph: the last 60 seconds.
pub const HISTORY: usize = 60;

/// One second's speeds, in bits per second.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Speeds {
    pub received_bps: f64,
    pub sent_bps: f64,
}

/// An adapter now: the [`crate::Event::TrafficSample`] event, every second.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdapterSample {
    pub adapter_id: String,
    /// The last second's speeds; `None` until two samples are in.
    pub now: Option<Speeds>,
    /// Bytes since midnight (local time).
    pub received_today: u64,
    pub sent_today: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrafficSample {
    pub adapters: Vec<AdapterSample>,
}

/// An adapter with its last minute: reply to `traffic.state`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdapterTraffic {
    #[serde(flatten)]
    pub sample: AdapterSample,
    /// Oldest first, at most [`HISTORY`]; the last is `now`.
    pub history: Vec<Speeds>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrafficState {
    pub adapters: Vec<AdapterTraffic>,
}

/// Reply to `traffic.public_ip`: the address the internet sees this PC at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicIpReply {
    pub address: IpAddr,
}
