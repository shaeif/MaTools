//! Port Check: whether TCP or UDP ports on a host are open, closed or
//! filtered. Mirrored by `app/src/widgets/ports/ports.ts`.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

/// How long each port has to answer.
pub const TIMEOUT_MS: u32 = 2000;
/// The most ports one check may try.
pub const MAX_PORTS: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Transport {
    Tcp,
    Udp,
}

/// The request to check ports on a host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortCheckRequest {
    /// An IP address or a host name.
    pub host: String,
    pub ports: Vec<u16>,
    pub protocol: Transport,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PortStatus {
    /// TCP: the connection was accepted. UDP: the port answered.
    Open,
    /// TCP: refused. UDP: ICMP port unreachable.
    Closed,
    /// No answer in time (for UDP, open but silent looks the same).
    Filtered,
}

/// How one port answered.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortResult {
    pub port: u16,
    pub status: PortStatus,
    /// The usual service on the port, e.g. `HTTPS`.
    pub service: Option<String>,
    /// An open web port's page title.
    pub title: Option<String>,
    /// How long an open port took to answer.
    pub time_ms: Option<f64>,
}

/// The latest check. Reply to the Port Check requests and the
/// [`crate::Event::PortsChanged`] event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortCheckState {
    pub running: bool,
    /// As typed; `None` before the first check.
    pub host: Option<String>,
    pub address: Option<IpAddr>,
    pub protocol: Transport,
    /// The ports asked for, in order.
    pub ports: Vec<u16>,
    /// One per port checked so far, in the order of `ports`.
    pub results: Vec<PortResult>,
}

/// A port this PC listens on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListeningPort {
    pub protocol: Transport,
    /// The local address; `0.0.0.0` or `::` for every address.
    pub address: IpAddr,
    pub port: u16,
    pub pid: u32,
    /// The program, e.g. `svchost.exe`; `None` if it has ended.
    pub program: Option<String>,
    /// Windows services running in that program.
    pub services: Vec<String>,
}

/// Reply to `ports.listening`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListeningReply {
    /// By port, then TCP before UDP, then address, then process; each
    /// socket once (a program may bind the same one several times).
    pub ports: Vec<ListeningPort>,
}
