use std::io;

use super::FakeHost;
use crate::wifi::{Wifi, WifiBss, WifiStatus};

/// The fake's Wi-Fi: an adapter (or none), the networks it hears, the keys
/// saved for profiles and what was asked of it.
#[derive(Debug, Default)]
pub(super) struct Radio {
    status: Option<WifiStatus>,
    heard: Vec<WifiBss>,
    /// Heard once the next scan finishes.
    after_scan: Option<Vec<WifiBss>>,
    keys: Vec<(String, Option<String>)>,
    scans: usize,
    reads: usize,
}

impl Wifi for FakeHost {
    fn wifi_status(&self) -> io::Result<Option<WifiStatus>> {
        self.state().radio.reads += 1;
        self.fails("wifi_status")?;
        Ok(self.state().radio.status.clone())
    }

    fn wifi_networks(&self) -> io::Result<Vec<WifiBss>> {
        self.fails("wifi_networks")?;
        Ok(self.state().radio.heard.clone())
    }

    fn wifi_scan(&self) -> io::Result<()> {
        self.fails("wifi_scan")?;
        let mut state = self.state();
        state.radio.scans += 1;
        if let Some(next) = state.radio.after_scan.take() {
            state.radio.heard = next;
        }
        Ok(())
    }

    fn wifi_key(&self, profile: &str) -> io::Result<Option<String>> {
        self.fails("wifi_key")?;
        let state = self.state();
        match state.radio.keys.iter().find(|(p, _)| p == profile) {
            Some((_, key)) => Ok(key.clone()),
            None => Err(io::Error::new(io::ErrorKind::NotFound, "no such profile")),
        }
    }

    fn wifi_disconnect(&self) -> io::Result<()> {
        self.fails("wifi_disconnect")?;
        if let Some(status) = &mut self.state().radio.status {
            status.link = None;
        }
        Ok(())
    }
}

impl FakeHost {
    /// The Wi-Fi adapter and its connection; `None` for a PC without one.
    pub fn set_wifi(&self, status: Option<WifiStatus>) {
        self.state().radio.status = status;
    }

    /// The access points the adapter hears.
    pub fn set_wifi_networks(&self, heard: Vec<WifiBss>) {
        self.state().radio.heard = heard;
    }

    /// How many times the Wi-Fi was read.
    pub fn recorded_wifi_reads(&self) -> usize {
        self.state().radio.reads
    }

    /// What the adapter hears once the next scan finishes.
    pub fn set_wifi_networks_after_scan(&self, heard: Vec<WifiBss>) {
        self.state().radio.after_scan = Some(heard);
    }

    /// The key saved in a profile (`None`: a network without one).
    pub fn set_wifi_key(&self, profile: &str, key: Option<&str>) {
        self.state()
            .radio
            .keys
            .push((profile.to_string(), key.map(str::to_string)));
    }

    pub fn wifi_scans(&self) -> usize {
        self.state().radio.scans
    }
}
