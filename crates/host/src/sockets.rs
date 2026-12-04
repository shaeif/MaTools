//! Network sockets for the servers (syslog, DHCP, TFTP, …).
//!
//! Sockets are asynchronous so a server can wait for traffic on the service's
//! Tokio runtime without holding a thread.

use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;

/// A boxed future that can be sent between threads.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// A bound UDP socket. Dropping it closes the socket.
pub trait UdpSocket: Send + Sync {
    /// Waits for the next datagram; returns its length and sender. A
    /// datagram longer than `buffer` may be dropped: pass 64 KiB to get
    /// every one.
    fn recv_from<'a>(
        &'a self,
        buffer: &'a mut [u8],
    ) -> BoxFuture<'a, io::Result<(usize, SocketAddr)>>;

    /// The address and port the socket is bound to.
    fn local_addr(&self) -> io::Result<SocketAddr>;

    /// Sends one datagram.
    fn send_to<'a>(&'a self, data: &'a [u8], to: SocketAddr) -> BoxFuture<'a, io::Result<usize>>;
}

pub trait Sockets {
    /// Opens a UDP socket on this local address and port, allowed to send
    /// broadcasts. Bound to one address, it also receives broadcasts
    /// arriving on that address's interface. Fails with
    /// [`io::ErrorKind::AddrInUse`] if another program has the port, or
    /// [`io::ErrorKind::AddrNotAvailable`] if the PC has no such address.
    /// Call it on a Tokio runtime.
    fn bind_udp(&self, local: SocketAddr) -> io::Result<Box<dyn UdpSocket>>;
}
