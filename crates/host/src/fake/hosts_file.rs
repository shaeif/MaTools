use std::io;

use super::FakeHost;
use crate::HostsFile;

/// The fake's hosts file and what was written.
#[derive(Debug, Default)]
pub(super) struct Hosts {
    bytes: Vec<u8>,
    backups: Vec<Vec<u8>>,
}

impl HostsFile for FakeHost {
    fn read_hosts(&self) -> io::Result<Vec<u8>> {
        self.fails("read_hosts")?;
        Ok(self.state().hosts.bytes.clone())
    }

    fn back_up_hosts(&self, bytes: &[u8]) -> io::Result<()> {
        self.fails("back_up_hosts")?;
        self.state().hosts.backups.push(bytes.to_vec());
        Ok(())
    }

    fn write_hosts(&self, bytes: &[u8]) -> io::Result<()> {
        self.fails("write_hosts")?;
        self.state().hosts.bytes = bytes.to_vec();
        Ok(())
    }
}

impl FakeHost {
    /// The hosts file's contents, as if edited by hand.
    pub fn set_hosts(&self, bytes: &[u8]) {
        self.state().hosts.bytes = bytes.to_vec();
    }

    pub fn hosts(&self) -> Vec<u8> {
        self.state().hosts.bytes.clone()
    }

    /// Every backup written, oldest first.
    pub fn hosts_backups(&self) -> Vec<Vec<u8>> {
        self.state().hosts.backups.clone()
    }
}
