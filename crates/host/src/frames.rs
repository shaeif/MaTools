//! Raw link-layer frames (Neighbor Discovery, Packet Capture), which Windows only allows
//! through a capture driver: Npcap, installed by the user (ADR 0003).

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::sync::mpsc;

/// Where the discovery protocols send their announcements: LLDP (nearest
/// bridge, non-TPMR bridge, customer bridge), CDP, FDP, EDP and SONMP.
/// Captures only see frames sent to these.
pub const DISCOVERY_DESTINATIONS: [[u8; 6]; 8] = [
    [0x01, 0x80, 0xC2, 0x00, 0x00, 0x0E],
    [0x01, 0x80, 0xC2, 0x00, 0x00, 0x03],
    [0x01, 0x80, 0xC2, 0x00, 0x00, 0x00],
    [0x01, 0x00, 0x0C, 0xCC, 0xCC, 0xCC],
    [0x01, 0xE0, 0x52, 0xCC, 0xCC, 0xCC],
    [0x00, 0xE0, 0x2B, 0x00, 0x00, 0x00],
    [0x01, 0x00, 0x81, 0x00, 0x01, 0x00],
    [0x01, 0x00, 0x81, 0x00, 0x01, 0x01],
];

/// Frames arriving on an adapter. Capturing stops when this is dropped.
pub struct Capture {
    /// The frames, whole; closed if capturing fails.
    pub frames: mpsc::Receiver<Vec<u8>>,
    /// Holds the capture; dropping it stops it.
    _guard: Box<dyn Send + Sync>,
}

impl Capture {
    pub fn new(frames: mpsc::Receiver<Vec<u8>>, guard: Box<dyn Send + Sync>) -> Self {
        Capture {
            frames,
            _guard: guard,
        }
    }
}

/// Something Npcap can capture on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureDevice {
    /// The adapter's id (as in [`crate::adapters::Adapter`]), or `Loopback`.
    pub id: String,
    pub description: String,
    pub loopback: bool,
    pub connected: bool,
}

/// What [`Frames::capture_packets`] captures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureOptions {
    /// In tcpdump's filter language; empty for everything.
    pub filter: String,
    /// Also packets for other devices.
    pub promiscuous: bool,
    /// Bytes kept of each packet.
    pub snapshot: u32,
}

/// A packet that passed an interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedPacket {
    /// When, in microseconds since 1970.
    pub time_us: u64,
    /// Its length on the wire.
    pub length: u32,
    /// What was kept of it.
    pub data: Vec<u8>,
}

/// Packets passing an interface. Capturing stops when this is dropped.
pub struct PacketCapture {
    /// How each packet begins, by libpcap's `DLT_` number.
    pub link_type: i32,
    packets: mpsc::Receiver<Vec<CapturedPacket>>,
    dropped: Arc<AtomicU64>,
    guard: Option<Box<dyn Send + Sync>>,
}

impl PacketCapture {
    pub fn new(
        link_type: i32,
        packets: mpsc::Receiver<Vec<CapturedPacket>>,
        dropped: Arc<AtomicU64>,
        guard: Box<dyn Send + Sync>,
    ) -> Self {
        PacketCapture {
            link_type,
            packets,
            dropped,
            guard: Some(guard),
        }
    }

    /// The next packets, a few times a second at most; `None` once
    /// capturing has stopped, or failed, and every packet was given.
    pub async fn next(&mut self) -> Option<Vec<CapturedPacket>> {
        self.packets.recv().await
    }

    /// Stops capturing; [`Self::next`] still gives what was captured.
    pub fn stop(&mut self) {
        self.guard = None;
    }

    /// Packets missed so far because the PC could not keep up.
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

pub trait Frames {
    /// Whether Npcap is installed.
    fn npcap_installed(&self) -> bool;

    /// Starts capturing the frames sent to [`DISCOVERY_DESTINATIONS`] on an
    /// adapter. Fails with [`io::ErrorKind::NotFound`] without Npcap.
    fn capture_frames(&self, adapter_id: &str) -> io::Result<Capture>;

    /// Sends one whole frame from an adapter. Blocks briefly.
    fn send_frame(&self, adapter_id: &str, frame: &[u8]) -> io::Result<()>;

    /// What can be captured on. Fails with [`io::ErrorKind::NotFound`]
    /// without Npcap. Blocks.
    fn capture_devices(&self) -> io::Result<Vec<CaptureDevice>>;

    /// Starts capturing on a [`CaptureDevice`]. Fails with
    /// [`io::ErrorKind::NotFound`] without Npcap and
    /// [`io::ErrorKind::InvalidInput`], saying what is wrong, if the filter
    /// can't be read. Blocks.
    fn capture_packets(
        &self,
        device_id: &str,
        options: &CaptureOptions,
    ) -> io::Result<PacketCapture>;
}
