//! Hosts File: the entries of the hosts file, switched, removed and added
//! in one save. Mirrored by `app/src/widgets/hosts/hosts.ts`.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

/// An entry: `address names... # comment`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostsEntry {
    /// The line it is on (from 0), or `None` for one being added.
    pub line: Option<usize>,
    pub enabled: bool,
    pub address: IpAddr,
    pub names: Vec<String>,
    pub comment: Option<String>,
}

/// Reply to `hosts.state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostsState {
    /// Identifies the file's contents; a save must name the version it
    /// started from.
    pub version: String,
    pub entries: Vec<HostsEntry>,
}

/// The entries as the technician left them: existing ones (by line) that
/// are missing are removed, the enabled flag of the others is applied, and
/// those without a line are added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveRequest {
    pub version: String,
    pub entries: Vec<HostsEntry>,
    pub flush_dns: bool,
}

/// Reply to `hosts.save`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveReply {
    pub state: HostsState,
    /// The backup written before saving, e.g. `hosts.bak`.
    pub backup: String,
    /// `None` when not asked to flush DNS; otherwise whether it worked.
    pub dns_flushed: Option<bool>,
}
