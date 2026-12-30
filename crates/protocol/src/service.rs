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
    /// What the Windows account of the app that asked may have the service
    /// change. Missing from services before 0.2.11, which let every account
    /// change the PC.
    #[serde(default)]
    pub permission: Permission,
    /// MaTools runs without its service (the Microsoft Store version):
    /// Windows asks before each change, and servers stop with the app.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub in_app: bool,
}

/// What an account may have the service change: requests for which
/// [`crate::Request::changes_pc`] is true are refused with `needs_approval`
/// for [`Permission::NotApproved`]. Mirrors `Permission` in
/// `app/src/lib/service/client.ts`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    /// In the Administrators group, also while not elevated.
    #[default]
    Administrator,
    /// In the Network Configuration Operators group: an administrator
    /// approved the account.
    Approved,
    /// Neither: the service only reads for this account until an
    /// administrator approves it.
    NotApproved,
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
    /// A running Packet Capture.
    Capture,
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
