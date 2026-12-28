use std::io;

use super::FakeHost;
use crate::Fixes;

impl Fixes for FakeHost {
    fn flush_dns(&self) -> io::Result<()> {
        self.record_fix("flush_dns")
    }

    fn clear_arp_cache(&self) -> io::Result<()> {
        self.record_fix("clear_arp_cache")
    }

    fn reset_network(&self) -> io::Result<()> {
        self.record_fix("reset_network")
    }
}

impl FakeHost {
    /// The named operation (`flush_dns`, `clear_arp_cache`,
    /// `reset_network`, `release_lease`, `renew_lease`) fails from now on.
    pub fn set_failing(&self, operation: &str) {
        self.state().failing.push(operation.to_string());
    }

    /// The fixes run, in order, by operation name.
    pub fn recorded_fixes(&self) -> Vec<String> {
        self.state().fixes.clone()
    }

    /// The user answers No to Windows' prompt from now on: every change
    /// that checks for failures ends with that.
    pub fn set_declining(&self, declining: bool) {
        self.state().declining = declining;
    }

    pub(super) fn fails(&self, operation: &str) -> io::Result<()> {
        let reads = ["windows_firewall_rules", "routes"];
        if self.state().declining && !reads.contains(&operation) {
            return Err(crate::elevation::declined());
        }
        if self.state().failing.iter().any(|f| f == operation) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{operation} failed"),
            ));
        }
        Ok(())
    }

    fn record_fix(&self, operation: &str) -> io::Result<()> {
        self.fails(operation)?;
        self.state().fixes.push(operation.to_string());
        Ok(())
    }
}
