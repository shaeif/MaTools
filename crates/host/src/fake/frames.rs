use std::io;

use tokio::sync::mpsc;

use super::FakeHost;
use crate::frames::{Capture, Frames};

/// The fake's link: whether Npcap is there, the captures open, and what was
/// sent.
#[derive(Debug)]
pub(super) struct Link {
    npcap: bool,
    captures: Vec<(String, mpsc::Sender<Vec<u8>>)>,
    sent: Vec<(String, Vec<u8>)>,
}

impl Default for Link {
    fn default() -> Self {
        Link {
            npcap: true,
            captures: Vec::new(),
            sent: Vec::new(),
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
        self.state().link.captures.clear();
    }

    /// The frames sent, by adapter, oldest first.
    pub fn sent_frames(&self) -> Vec<(String, Vec<u8>)> {
        self.state().link.sent.clone()
    }
}
