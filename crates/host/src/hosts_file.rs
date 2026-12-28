//! The hosts file (`%SystemRoot%\System32\drivers\etc\hosts`).

use std::io;

/// Name of the copy kept next to the hosts file before each save.
pub const BACKUP_NAME: &str = "hosts.bak";

pub trait HostsFile: crate::Fixes {
    /// The hosts file as stored.
    fn read_hosts(&self) -> io::Result<Vec<u8>>;

    /// Writes `bytes` to [`BACKUP_NAME`] next to the hosts file, replacing
    /// the previous backup.
    fn back_up_hosts(&self, bytes: &[u8]) -> io::Result<()>;

    /// Replaces the hosts file. Needs administrator rights.
    fn write_hosts(&self, bytes: &[u8]) -> io::Result<()>;

    /// Backs up `before`, writes `after` and, if asked, empties the DNS
    /// cache, as one change. Whether the cache was emptied, if asked.
    fn save_hosts(&self, before: &[u8], after: &[u8], flush_dns: bool) -> io::Result<Option<bool>> {
        self.back_up_hosts(before)?;
        self.write_hosts(after)?;
        Ok(flush_dns.then(|| self.flush_dns().is_ok()))
    }
}
