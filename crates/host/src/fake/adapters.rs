use std::io;

use super::FakeHost;
use crate::Adapters;
use crate::adapters::Adapter;

impl Adapters for FakeHost {
    fn adapters(&self) -> io::Result<Vec<Adapter>> {
        Ok(self.state().adapters.clone())
    }
}

impl FakeHost {
    /// Replaces the PC's adapters.
    pub fn set_adapters(&self, adapters: Vec<Adapter>) {
        self.state().adapters = adapters;
    }

    /// Changes one adapter in place, as Windows would when a cable is
    /// plugged in or an address changes.
    pub fn change_adapter(&self, id: &str, change: impl FnOnce(&mut Adapter)) {
        let mut state = self.state();
        let adapter = state
            .adapters
            .iter_mut()
            .find(|a| a.id == id)
            .unwrap_or_else(|| panic!("no fake adapter {id}"));
        change(adapter);
    }
}
