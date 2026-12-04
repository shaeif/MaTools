//! The hosts file (`%SystemRoot%\System32\drivers\etc\hosts`).

use std::io;

/// Name of the copy kept next to the hosts file before each save.
pub const BACKUP_NAME: &str = "hosts.bak";

pub trait HostsFile {
    /// The hosts file as stored.
    fn read_hosts(&self) -> io::Result<Vec<u8>>;

    /// Writes `bytes` to [`BACKUP_NAME`] next to the hosts file, replacing
    /// the previous backup.
    fn back_up_hosts(&self, bytes: &[u8]) -> io::Result<()>;

    /// Replaces the hosts file. Needs administrator rights.
    fn write_hosts(&self, bytes: &[u8]) -> io::Result<()>;
}
