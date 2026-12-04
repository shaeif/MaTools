//! TFTP Server: serving files from a root folder on one interface (UDP 69).
//! Mirrored by `app/src/widgets/tftp/tftp.ts`.

use std::net::Ipv4Addr;

use serde::{Deserialize, Serialize};

/// The root folder suggested before anything is saved.
pub const DEFAULT_ROOT: &str = r"C:\TFTP";

/// What the server serves, and what it allows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TftpSettings {
    /// The adapter served on.
    pub adapter_id: String,
    /// The folder files are read from and written to, e.g. `C:\TFTP`.
    pub root: String,
    /// Clients may upload files (off by default).
    #[serde(default)]
    pub allow_uploads: bool,
    /// Uploads may replace existing files (off by default).
    #[serde(default)]
    pub allow_overwrite: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferDirection {
    /// The client reads a file from this PC.
    Download,
    /// The client writes a file to this PC.
    Upload,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferStatus {
    Active,
    Done,
    Failed,
}

/// One file transfer, running or finished.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transfer {
    /// Counts up from 1 while the service runs.
    pub id: u64,
    pub client: Ipv4Addr,
    /// The file name as the client asked for it.
    pub file: String,
    pub direction: TransferDirection,
    /// The whole size, when known (downloads, and uploads that announce it).
    pub size: Option<u64>,
    /// Bytes sent or received so far.
    pub transferred: u64,
    pub status: TransferStatus,
    /// Why it failed.
    pub error: Option<String>,
    /// When it started, in milliseconds since 1970.
    pub started_at: u64,
}

/// The server's state. Reply to the TFTP requests and the
/// [`crate::Event::TftpChanged`] event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TftpState {
    pub running: bool,
    /// The saved settings; `None` until first saved.
    pub settings: Option<TftpSettings>,
    /// This PC's address the server answers on, while running.
    pub address: Option<Ipv4Addr>,
    /// Recent transfers, newest first.
    pub transfers: Vec<Transfer>,
}
