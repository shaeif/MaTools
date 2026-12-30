//! Packet Capture: the capture files it writes and reads, and what it shows
//! of packets: each one ([`decode`], [`dissect`]), the conversations they
//! belong to and what went wrong there ([`Tracker`]), filters over them
//! ([`Filter`]), a conversation's data ([`follow`]) and statistics
//! ([`Statistics`]).

mod decode;
mod file;
mod filter;
mod statistics;
mod streams;

pub use decode::{Decoded, Facts, Layer, Ports, Tcp, decode, dissect, flag};
pub use file::{FILE_HEADER_LENGTH, Opened, StoredPacket, file_header, file_name, open, record};
pub use filter::{Filter, Subject};
pub use statistics::{Conversation, Endpoint, ProtocolShare, Second, Statistics};
pub use streams::{Note, Part, Stream, Tracked, Tracker, follow};

/// How the bytes of a capture begin, by libpcap's `DLT_` number.
pub mod link {
    /// No link header but the address family in 4 bytes (loopback).
    pub const NULL: i32 = 0;
    pub const ETHERNET: i32 = 1;
    /// Straight to IP (VPN adapters).
    pub const RAW: i32 = 12;
}
