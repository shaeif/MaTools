use std::io;

use super::FakeHost;
use crate::Listeners;
use crate::listeners::Listener;

impl Listeners for FakeHost {
    fn listening(&self) -> io::Result<Vec<Listener>> {
        Ok(self.state().listeners.clone())
    }
}

impl FakeHost {
    /// The PC listens on these ports.
    pub fn set_listening(&self, listeners: &[Listener]) {
        self.state().listeners = listeners.to_vec();
    }
}
