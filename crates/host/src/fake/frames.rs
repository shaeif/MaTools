use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::sync::mpsc;

use super::FakeHost;
use crate::frames::{
    Capture, CaptureDevice, CaptureOptions, CapturedPacket, Frames, PacketCapture,
};

/// The fake's link: whether Npcap is there, the captures open, and what was
/// sent.
#[derive(Debug)]
pub(super) struct Link {
    npcap: bool,
    captures: Vec<(String, mpsc::Sender<Vec<u8>>)>,
    sent: Vec<(String, Vec<u8>)>,
    devices: Vec<CaptureDevice>,
    packets: Option<Packets>,
}

/// The packet capture open now (or last).
#[derive(Debug)]
struct Packets {
    device: String,
    options: CaptureOptions,
    /// Gone once stopped.
    sender: Arc<std::sync::Mutex<Option<mpsc::Sender<Vec<CapturedPacket>>>>>,
    dropped: Arc<AtomicU64>,
}

/// Ends the capture when dropped.
struct Stop(Arc<std::sync::Mutex<Option<mpsc::Sender<Vec<CapturedPacket>>>>>);

impl Drop for Stop {
    fn drop(&mut self) {
        *self.0.lock().expect("capture") = None;
    }
}

impl Default for Link {
    fn default() -> Self {
        Link {
            npcap: true,
            captures: Vec::new(),
            sent: Vec::new(),
            devices: Vec::new(),
            packets: None,
        }
    }
}

impl Frames for FakeHost {
    fn npcap_installed(&self) -> bool {
        self.state().link.npcap
    }

    fn capture_frames(&self, adapter_id: &str) -> io::Result<Capture> {
        self.fails("capture_frames")?;
        let mut state = self.state();
        if !state.link.npcap {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "Npcap is not installed",
            ));
        }
        if !state.adapters.iter().any(|a| a.id == adapter_id) {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("no adapter {adapter_id}"),
            ));
        }
        let (sender, frames) = mpsc::channel(256);
        state.link.captures.push((adapter_id.into(), sender));
        Ok(Capture::new(frames, Box::new(())))
    }

    fn send_frame(&self, adapter_id: &str, frame: &[u8]) -> io::Result<()> {
        self.fails("send_frame")?;
        let mut state = self.state();
        if !state.link.npcap {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "Npcap is not installed",
            ));
        }
        state.link.sent.push((adapter_id.into(), frame.to_vec()));
        Ok(())
    }

    fn capture_devices(&self) -> io::Result<Vec<CaptureDevice>> {
        self.fails("capture_devices")?;
        let state = self.state();
        if !state.link.npcap {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "Npcap is not installed",
            ));
        }
        Ok(state.link.devices.clone())
    }

    /// Like tcpdump, but the only filter it can't read is `nonsense`; it
    /// lets everything through.
    fn capture_packets(
        &self,
        device_id: &str,
        options: &CaptureOptions,
    ) -> io::Result<PacketCapture> {
        self.fails("capture_packets")?;
        if !self.npcap_installed() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "Npcap is not installed",
            ));
        }
        if options.filter == "nonsense" {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "syntax error"));
        }
        let (sender, packets) = mpsc::channel(256);
        let sender = Arc::new(std::sync::Mutex::new(Some(sender)));
        let dropped = Arc::new(AtomicU64::new(0));
        self.state().link.packets = Some(Packets {
            device: device_id.into(),
            options: options.clone(),
            sender: sender.clone(),
            dropped: dropped.clone(),
        });
        Ok(PacketCapture::new(
            1,
            packets,
            dropped,
            Box::new(Stop(sender)),
        ))
    }
}

impl FakeHost {
    pub fn set_npcap_installed(&self, installed: bool) {
        self.state().link.npcap = installed;
    }

    /// A frame arrives on the adapter, for every capture open there.
    pub fn receive_frame(&self, adapter_id: &str, frame: &[u8]) {
        let mut state = self.state();
        state
            .link
            .captures
            .retain(|(_, sender)| !sender.is_closed());
        for (id, sender) in &state.link.captures {
            if id == adapter_id {
                let _ = sender.try_send(frame.to_vec());
            }
        }
    }

    /// The adapters being captured on now.
    pub fn capturing(&self) -> Vec<String> {
        let mut state = self.state();
        state
            .link
            .captures
            .retain(|(_, sender)| !sender.is_closed());
        state
            .link
            .captures
            .iter()
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Capturing fails, as when the adapter goes away.
    pub fn end_captures(&self) {
        let mut state = self.state();
        state.link.captures.clear();
        if let Some(packets) = &state.link.packets {
            *packets.sender.lock().expect("capture") = None;
        }
    }

    pub fn set_capture_devices(&self, devices: Vec<CaptureDevice>) {
        self.state().link.devices = devices;
    }

    /// Packets pass the interface being captured on, all at once.
    pub fn pass_packets(&self, packets: Vec<CapturedPacket>) {
        let state = self.state();
        if let Some(open) = &state.link.packets
            && let Some(sender) = open.sender.lock().expect("capture").as_ref()
        {
            let _ = sender.try_send(packets);
        }
    }

    /// The PC has missed this many packets.
    pub fn set_dropped_packets(&self, dropped: u64) {
        if let Some(open) = &self.state().link.packets {
            open.dropped.store(dropped, Ordering::Relaxed);
        }
    }

    /// Where and how packets are being captured now.
    pub fn packet_capture(&self) -> Option<(String, CaptureOptions)> {
        let state = self.state();
        let open = state.link.packets.as_ref()?;
        let running = open.sender.lock().expect("capture").is_some();
        running.then(|| (open.device.clone(), open.options.clone()))
    }

    /// The frames sent, by adapter, oldest first.
    pub fn sent_frames(&self) -> Vec<(String, Vec<u8>)> {
        self.state().link.sent.clone()
    }
}
