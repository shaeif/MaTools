//! The ports this PC listens on and the programs that own them.

use std::io;
use std::net::IpAddr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Protocol {
    Tcp,
    Udp,
}

/// A TCP socket waiting for connections, or a bound UDP socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listener {
    pub protocol: Protocol,
    /// The local address; unspecified (`0.0.0.0`, `::`) for every address.
    pub address: IpAddr,
    pub port: u16,
    /// The owning process.
    pub pid: u32,
    /// Its program file name, e.g. `svchost.exe`; `None` if it has ended.
    pub program: Option<String>,
    /// The display names of the Windows services running in it.
    pub services: Vec<String>,
}

pub trait Listeners {
    /// Every listening TCP socket and bound UDP socket, IPv4 and IPv6.
    fn listening(&self) -> io::Result<Vec<Listener>>;
}
