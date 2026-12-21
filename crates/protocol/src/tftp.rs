//! File Server: serving files from a root folder on one interface, by TFTP,
//! FTP, SFTP or HTTP. Mirrored by `app/src/widgets/tftp/tftp.ts`.
//!
//! It began as the TFTP Server, so its requests, events and types are still
//! named `tftp`.

use std::net::Ipv4Addr;

use serde::{Deserialize, Serialize};

/// The root folder suggested before anything is saved.
pub const DEFAULT_ROOT: &str = r"C:\TFTP";

/// How clients reach the File Server.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileProtocol {
    /// UDP 69, no sign-in.
    #[default]
    Tftp,
    /// TCP 21, passive data on [`PASSIVE_PORTS`].
    Ftp,
    /// SSH on TCP 22.
    Sftp,
    /// Web browsers and curl on TCP 80.
    Http,
}

impl FileProtocol {
    /// The port clients connect to.
    pub fn port(self) -> u16 {
        match self {
            FileProtocol::Tftp => 69,
            FileProtocol::Ftp => 21,
            FileProtocol::Sftp => 22,
            FileProtocol::Http => 80,
        }
    }
}

/// The ports FTP clients are sent to for files and listings (passive mode).
pub const PASSIVE_PORTS: (u16, u16) = (50_000, 50_099);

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
    /// Uploads may replace existing files, and FTP and SFTP clients may
    /// delete files (off by default).
    #[serde(default)]
    pub allow_overwrite: bool,
    #[serde(default)]
    pub protocol: FileProtocol,
    /// FTP, SFTP and HTTP: the user name clients sign in with. Empty lets
    /// anyone in, with any name and password (FTP's "anonymous").
    #[serde(default)]
    pub user_name: String,
    /// FTP, SFTP and HTTP: the password that goes with
    /// [`TftpSettings::user_name`].
    #[serde(default)]
    pub password: String,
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
    /// SFTP: the fingerprint of the server's key (`SHA256:…`), which
    /// clients show the first time they connect. Once made it stays.
    #[serde(default)]
    pub host_key: Option<String>,
    /// Recent transfers, newest first.
    pub transfers: Vec<Transfer>,
}
