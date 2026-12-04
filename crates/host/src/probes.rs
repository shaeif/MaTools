//! Asking other devices whether they are there and what they are: ICMP
//! echo (ping), TCP connect, a UDP datagram, the MAC address the PC learned for an address
//! (ARP for IPv4, neighbor discovery for IPv6), its reverse DNS name, and
//! its web page.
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

/// What came back from one UDP datagram.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UdpAnswer {
    /// The port answered with this datagram.
    Reply(Vec<u8>),
    /// The device said nothing listens on the port (ICMP port unreachable).
    Unreachable,
    /// Nothing came back in time: open and silent, or filtered.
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

    /// Sends `payload` to UDP port `to` and waits for an answer.
    fn probe_udp<'a>(
        &'a self,
        to: SocketAddr,
        payload: &'a [u8],
        timeout: Duration,
    ) -> BoxFuture<'a, io::Result<UdpAnswer>>;

    /// The MAC address the PC has learned for `address`, if it has one that
    /// is still believed to be right.
    fn neighbor_mac(&self, address: IpAddr) -> io::Result<Option<[u8; 6]>>;

    /// The addresses a host name resolves to (DNS, the hosts file, …).
    /// Fails with [`io::ErrorKind::NotFound`] if it doesn't resolve.
    fn resolve<'a>(&'a self, name: &'a str) -> BoxFuture<'a, io::Result<Vec<IpAddr>>>;

    /// The name reverse DNS gives for `address`; `None` if it has none.
    fn reverse_dns(&self, address: IpAddr) -> BoxFuture<'_, io::Result<Option<String>>>;

    /// The start of the page at `/` on `to` (up to 64 KiB), over HTTPS when
    /// `secure`. Certificates aren't checked: devices use their own.
    /// Redirects are followed.
    fn web_page(
        &self,
        to: SocketAddr,
        secure: bool,
        timeout: Duration,
    ) -> BoxFuture<'_, io::Result<Vec<u8>>>;
}

/// The most of a web page read.
pub const WEB_PAGE_LIMIT: usize = 64 * 1024;
