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

/// A server the service can run. Mirrors `ServerName` in
/// `app/src/lib/service/client.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Server {
    Dhcp,
    Tftp,
    Syslog,
    /// Neighbor Discovery's listener (and its optional LLDP announcements).
    Neighbors,
    /// The iperf3 server of Speed Test.
    Iperf,
}

/// Reply to [`crate::Request::RunningServers`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunningServersReply {
    pub running: Vec<Server>,
}

/// [`crate::Event::ServerChanged`]: a server started or stopped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerChange {
    pub server: Server,
    pub running: bool,
}
