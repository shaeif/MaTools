//! Network sockets for the servers (syslog, DHCP, the File Server, …).
//!
//! Sockets are asynchronous so a server can wait for traffic on the service's
//! Tokio runtime without holding a thread.

use std::future::Future;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::pin::Pin;

use tokio::io::{AsyncRead, AsyncWrite};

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

/// A TCP connection. Dropping it closes the connection.
pub trait TcpStream: AsyncRead + AsyncWrite + Send + Unpin {}

impl<T: AsyncRead + AsyncWrite + Send + Unpin> TcpStream for T {}

/// A TCP port taking connections. Dropping it stops taking them.
pub trait TcpListener: Send + Sync {
    /// Waits for the next connection; returns it and where it came from.
    fn accept(&self) -> BoxFuture<'_, io::Result<(Box<dyn TcpStream>, SocketAddr)>>;

    /// The address and port it listens on.
    fn local_addr(&self) -> io::Result<SocketAddr>;
}

pub trait Sockets {
    /// Opens a UDP socket on this local address and port, allowed to send
    /// broadcasts. Bound to one address, it also receives broadcasts
    /// arriving on that address's interface. Fails with
    /// [`io::ErrorKind::AddrInUse`] if another program has the port, or
    /// [`io::ErrorKind::AddrNotAvailable`] if the PC has no such address.
    /// Call it on a Tokio runtime.
    fn bind_udp(&self, local: SocketAddr) -> io::Result<Box<dyn UdpSocket>>;

    /// Listens for TCP connections on this local address and port (port 0
    /// for any free one). Fails like [`Sockets::bind_udp`]. Call it on a
    /// Tokio runtime.
    fn bind_tcp(&self, local: SocketAddr) -> io::Result<Box<dyn TcpListener>>;

    /// Connects to `to` from this PC's address `from` (so the connection
    /// leaves by that address's interface).
    fn open_tcp(
        &self,
        from: Ipv4Addr,
        to: SocketAddr,
    ) -> BoxFuture<'static, io::Result<Box<dyn TcpStream>>>;
}
