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

/// The receiver's state. Reply to the syslog requests and the
/// [`crate::Event::SyslogChanged`] event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyslogState {
    pub running: bool,
    /// The adapter it listens on (while running), or will listen on when
    /// started (`None`: none chosen yet).
    pub adapter_id: Option<String>,
    /// The address it listens on, while running.
    pub address: Option<Ipv4Addr>,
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
