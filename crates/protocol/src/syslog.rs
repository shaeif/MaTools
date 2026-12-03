//! Syslog: the receiver on UDP 514 and the messages it gets. Mirrored by
//! `app/src/widgets/syslog/types.ts`.

use std::net::{IpAddr, Ipv4Addr};

use serde::{Deserialize, Serialize};

/// The syslog port.
pub const PORT: u16 = 514;

/// How serious a message is. Lower is worse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Emergency,
    Alert,
    Critical,
    Error,
    Warning,
    Notice,
    Info,
    Debug,
}

/// One message received.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyslogMessage {
    /// Counts up from 1 while the service runs.
    pub id: u64,
    /// When it arrived, in milliseconds since 1970 (UTC).
    pub received_at: u64,
    /// The address it came from.
    pub from: IpAddr,
    /// The name the device gave, or its address.
    pub device: String,
    pub severity: Severity,
    /// 0–23, e.g. 23 for local7.
    pub facility: u8,
    pub text: String,
}

/// When a new log file is started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewFile {
    /// `syslog-2026-12-03.log`
    EveryDay,
    /// `syslog-2026-12-03-16.log`
    EveryHour,
    /// At 10 MB, named by the time the file starts.
    At10Mb,
    /// One file, `syslog.log`.
    Never,
}

/// Saving messages to files, as the technician set it up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveSettings {
    pub enabled: bool,
    /// A full Windows path, e.g. `C:\Logs\Syslog`.
    pub folder: String,
    pub new_file: NewFile,
    /// Files older than this many days are deleted; `None` keeps them all.
    pub keep_days: Option<u32>,
}

impl Default for SaveSettings {
    fn default() -> Self {
        SaveSettings {
            enabled: false,
            folder: r"C:\Logs\Syslog".into(),
            new_file: NewFile::EveryDay,
            keep_days: Some(30),
        }
    }
}

/// The file messages are being written to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WritingFile {
    /// The file name, e.g. `syslog-2026-12-03.log`.
    pub name: String,
    /// Its size in bytes.
    pub size: u64,
}

/// The receiver's state. Reply to the syslog requests (other than
/// `syslog.messages`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyslogState {
    pub running: bool,
    /// The adapter it listens on (while running), or will listen on when
    /// started (`None`: none chosen yet).
    pub adapter_id: Option<String>,
    /// The address it listens on, while running.
    pub address: Option<Ipv4Addr>,
    pub saving: SaveSettings,
    /// The file being written, once a message was saved.
    pub writing: Option<WritingFile>,
    /// The last message could not be written to the folder.
    pub save_failed: bool,
}

/// [`crate::Request::SyslogStart`]: listen on this adapter's address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartRequest {
    pub adapter_id: String,
}

/// Reply to [`crate::Request::SyslogMessages`]: what was received, oldest
/// first, up to the service's limit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessagesReply {
    pub messages: Vec<SyslogMessage>,
}
