//! Raw link-layer frames (Neighbor Discovery), which Windows only allows
//! through a capture driver: Npcap, installed by the user (ADR 0003).

use std::io;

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

pub trait Frames {
    /// Whether Npcap is installed.
    fn npcap_installed(&self) -> bool;

    /// Starts capturing the frames sent to [`DISCOVERY_DESTINATIONS`] on an
    /// adapter. Fails with [`io::ErrorKind::NotFound`] without Npcap.
    fn capture_frames(&self, adapter_id: &str) -> io::Result<Capture>;

    /// Sends one whole frame from an adapter. Blocks briefly.
    fn send_frame(&self, adapter_id: &str, frame: &[u8]) -> io::Result<()>;
}
