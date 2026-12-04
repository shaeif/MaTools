//! Asking other devices whether they are there: ICMP echo (ping), TCP
//! connect, and the MAC address the PC learned for an address (ARP for
//! IPv4, neighbor discovery for IPv6).
//!
//! Probes are asynchronous so a scan can keep hundreds in flight on the
//! service's Tokio runtime.

use std::io;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use crate::sockets::BoxFuture;

/// How to send one echo request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EchoOptions {
    /// How long to wait for the answer.
    pub timeout: Duration,
    /// Hops the request may take; `None` for the system default.
    pub ttl: Option<u8>,
    /// Bytes of data in the request.
    pub size: u16,
}

impl Default for EchoOptions {
    fn default() -> Self {
        EchoOptions {
            timeout: Duration::from_secs(1),
            ttl: None,
            size: 32,
        }
    }
}

/// What came back from one echo request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Echo {
    /// The address answered.
    Reply { from: IpAddr, time: Duration },
    /// A router on the way dropped it because its hops ran out.
    TtlExpired { from: IpAddr, time: Duration },
    /// A router said the address can't be reached.
    Unreachable { from: Option<IpAddr> },
    /// Nothing came back in time.
    NoAnswer,
}

/// What came back from one TCP connect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Connect {
    /// The port accepted the connection (closed again at once).
    Open { time: Duration },
    /// The device refused: it is there, the port is closed.
    Refused,
    /// Nothing came back in time, or the address can't be reached.
    NoAnswer,
}

pub trait Probes {
    /// Sends one echo request and waits for what comes back.
    fn echo(&self, to: IpAddr, options: EchoOptions) -> BoxFuture<'_, io::Result<Echo>>;

    /// Opens a TCP connection to `to` and closes it again.
    fn connect_tcp(&self, to: SocketAddr, timeout: Duration) -> BoxFuture<'_, io::Result<Connect>>;

    /// The MAC address the PC has learned for `address`, if it has one that
    /// is still believed to be right.
    fn neighbor_mac(&self, address: IpAddr) -> io::Result<Option<[u8; 6]>>;
}
