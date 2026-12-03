//! Requests about the MaTools Service itself.

use serde::{Deserialize, Serialize};

/// Reply to [`crate::Request::ServiceStatus`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusReply {
    /// The service's version, e.g. `0.1.0`.
    pub version: String,
    /// The service's [`crate::PROTOCOL_VERSION`].
    pub protocol_version: u32,
    /// Whole seconds since the service started, by the host clock.
    pub uptime_seconds: u64,
}
