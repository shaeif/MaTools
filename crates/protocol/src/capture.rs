//! Packet Capture: recording what passes one interface (through Npcap), to
//! a `.pcap` file and for the widget to show and analyse, and doing the same
//! with a capture file. Mirrored by
//! `app/src/widgets/capture/capture.ts`.

use serde::{Deserialize, Serialize};

/// The most bytes kept of a packet: all of it, for any real one. Also what
/// tcpdump keeps by default.
pub const WHOLE_PACKET: u32 = 262_144;
/// The longest filter accepted, in bytes.
pub const LONGEST_FILTER: usize = 2000;
/// The most packets in one [`PacketsReply`].
pub const MOST_PACKETS: usize = 500;

/// What to capture and when to stop, as the technician set it up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureSettings {
    pub interface_id: Option<String>,
    /// In tcpdump's filter language, e.g. `host 10.0.0.1 and port 53`;
    /// empty for everything.
    pub filter: String,
    /// Also packets for other devices that reach the interface.
    pub promiscuous: bool,
    /// Bytes kept of each packet; `None` keeps all of it.
    pub snapshot: Option<u32>,
    /// Stops by itself after this many packets, seconds or megabytes,
    /// whichever is first; `None`: no such limit.
    pub stop_packets: Option<u64>,
    pub stop_seconds: Option<u32>,
    pub stop_megabytes: Option<u32>,
    /// Write a new `.pcap` file in `folder` for each capture.
    pub save: bool,
    /// A full Windows path, e.g. `C:\Logs\Captures`.
    pub folder: String,
}

impl Default for CaptureSettings {
    fn default() -> Self {
        CaptureSettings {
            interface_id: None,
            filter: String::new(),
            promiscuous: true,
            snapshot: None,
            stop_packets: None,
            stop_seconds: None,
            stop_megabytes: Some(100),
            save: true,
            folder: r"C:\Logs\Captures".into(),
        }
    }
}

/// Something that can be captured on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Interface {
    pub id: String,
    /// The adapter's Windows name; `None` for what Windows doesn't list as
    /// an adapter.
    pub name: Option<String>,
    pub description: String,
    /// Its main IPv4 address.
    pub address: Option<String>,
    pub connected: bool,
    /// Traffic between programs on this PC.
    pub loopback: bool,
}

/// Reply to [`crate::Request::CaptureInterfaces`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterfacesReply {
    pub interfaces: Vec<Interface>,
}

/// Why a capture ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ended {
    Stopped,
    PacketLimit,
    TimeLimit,
    SizeLimit,
    /// The interface stopped delivering, e.g. it was unplugged.
    InterfaceGone,
    /// The file could not be written, e.g. the disk is full.
    SaveFailed,
}

/// The file a capture was, or is being, written to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureFile {
    pub folder: String,
    pub name: String,
    pub size: u64,
}

/// Reply to `capture.state`, `start` and `stop`, and the
/// [`crate::Event::CaptureChanged`] event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureState {
    /// Npcap is installed; nothing can be captured without it.
    pub npcap: bool,
    pub running: bool,
    /// Those of this or the last capture.
    pub settings: CaptureSettings,
    /// Counts the captures since the service started; 0: none yet. Packet
    /// ids start over with each.
    pub run: u64,
    /// Milliseconds since 1970.
    pub started_ms: Option<u64>,
    pub ended_ms: Option<u64>,
    pub ended: Option<Ended>,
    /// Packets captured, and their size on the wire.
    pub packets: u64,
    pub bytes: u64,
    /// Packets missed because the PC could not keep up.
    pub dropped: u64,
    pub file: Option<CaptureFile>,
    /// The file being shown, if these packets came from one.
    pub opened: Option<String>,
    /// How many of the packets are still held to show: the newest of a
    /// capture, the first of a file.
    pub kept: u64,
    /// The file had more packets than can be held.
    pub partial: bool,
}

/// [`crate::Request::CapturePackets`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PacketsRequest {
    /// Only packets with a higher id.
    pub after: u64,
    /// Only packets with a lower id.
    #[serde(default)]
    pub before: Option<u64>,
    /// Only packets this display filter lets through; empty for all. An
    /// unreadable one is refused with `bad_display_filter` and what is
    /// wrong with it.
    #[serde(default)]
    pub filter: String,
}

/// A conversation, counted from 0: TCP and UDP apart, as in Wireshark's
/// `tcp.stream` and `udp.stream`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stream {
    pub tcp: bool,
    pub number: u32,
}

/// What stands out about a TCP packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Note {
    Retransmission,
    OutOfOrder,
    /// Data before this was not captured.
    MissingBefore,
    DuplicateAck,
    ZeroWindow,
    KeepAlive,
    Reset,
}

/// One packet, as a line in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Packet {
    /// Counts up from 1 in each capture.
    pub id: u64,
    /// Microseconds since 1970.
    pub time_us: u64,
    pub source: String,
    pub destination: String,
    pub protocol: String,
    /// On the wire, also if less was kept.
    pub length: u32,
    pub info: String,
    pub stream: Option<Stream>,
    pub note: Option<Note>,
}

/// The newest packets asked for, oldest first, at most [`MOST_PACKETS`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PacketsReply {
    pub run: u64,
    pub packets: Vec<Packet>,
    /// How many there are, with those that didn't fit.
    pub matching: u64,
}

/// [`crate::Request::CapturePacket`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PacketRequest {
    pub id: u64,
}

/// One protocol's part of a packet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layer {
    pub name: String,
    pub summary: String,
    /// The bytes it takes up.
    pub start: usize,
    pub length: usize,
    /// Names and values, in order.
    pub fields: Vec<(String, String)>,
}

/// One packet in full.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PacketReply {
    pub id: u64,
    /// Outermost first.
    pub layers: Vec<Layer>,
    /// The bytes kept, in hexadecimal.
    pub data: String,
}

/// [`crate::Request::CaptureOpen`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenRequest {
    /// The full path of a `.pcap` or `.pcapng` file.
    pub path: String,
}

/// [`crate::Request::CaptureSave`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveRequest {
    /// As in [`PacketsRequest::filter`].
    pub filter: String,
    /// The folder for the new file.
    pub folder: String,
}

/// Reply to [`crate::Request::CaptureSave`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveReply {
    pub file: CaptureFile,
    pub packets: u64,
}

/// [`crate::Request::CaptureFollow`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowRequest {
    pub stream: Stream,
}

/// A stretch of a conversation's data from one side.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    pub from_a: bool,
    /// In hexadecimal.
    pub data: String,
}

/// The data of a conversation, in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowReply {
    /// The side whose packet came first, and the other: address and port.
    pub a: String,
    pub b: String,
    pub parts: Vec<Part>,
    /// Only the beginning is here.
    pub more: bool,
}

/// [`crate::Request::CaptureStatistics`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatisticsRequest {
    /// As in [`PacketsRequest::filter`].
    pub filter: String,
}

/// A protocol within those around it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolShare {
    pub name: String,
    pub depth: usize,
    pub packets: u64,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conversation {
    /// The side whose packet came first.
    pub a: String,
    pub b: String,
    pub protocol: String,
    pub stream: Option<Stream>,
    pub packets_a_to_b: u64,
    pub bytes_a_to_b: u64,
    pub packets_b_to_a: u64,
    pub bytes_b_to_a: u64,
    pub duration_us: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Endpoint {
    pub address: String,
    pub packets_sent: u64,
    pub bytes_sent: u64,
    pub packets_received: u64,
    pub bytes_received: u64,
}

/// A step of the traffic over time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    /// Seconds since the first packet.
    pub at: u64,
    pub packets: u64,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Noted {
    pub note: Note,
    pub packets: u64,
}

/// What the packets held are made of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatisticsReply {
    pub packets: u64,
    pub bytes: u64,
    pub duration_us: u64,
    /// Each after the one around it.
    pub protocols: Vec<ProtocolShare>,
    /// Those with the most bytes first.
    pub conversations: Vec<Conversation>,
    pub endpoints: Vec<Endpoint>,
    /// How many seconds each step takes.
    pub step_seconds: u64,
    pub over_time: Vec<Step>,
    pub notes: Vec<Noted>,
}
