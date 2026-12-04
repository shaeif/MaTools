use std::io;
use std::path::PathBuf;

use super::WindowsHost;
use crate::HostsFile;
use crate::hosts_file::BACKUP_NAME;

fn folder() -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    PathBuf::from(root).join(r"System32\drivers\etc")
}

impl HostsFile for WindowsHost {
    fn read_hosts(&self) -> io::Result<Vec<u8>> {
        std::fs::read(folder().join("hosts"))
    }

    fn back_up_hosts(&self, bytes: &[u8]) -> io::Result<()> {
        std::fs::write(folder().join(BACKUP_NAME), bytes)
    }

    fn write_hosts(&self, bytes: &[u8]) -> io::Result<()> {
        std::fs::write(folder().join("hosts"), bytes)
    }
}
