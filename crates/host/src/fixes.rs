//! Repairs for common network trouble (Quick Actions).

use std::io;

/// Each call blocks (some for seconds): call them off the async runtime.
pub trait Fixes {
    /// Empties Windows' cache of looked-up names.
    fn flush_dns(&self) -> io::Result<()>;

    /// Forgets every IPv4 neighbour (the ARP cache), on every adapter.
    fn clear_arp_cache(&self) -> io::Result<()>;

    /// Resets Winsock and the TCP/IP stack to their defaults. Takes effect
    /// after the PC restarts.
    fn reset_network(&self) -> io::Result<()>;
}
