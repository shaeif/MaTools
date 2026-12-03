use std::time::{Duration, SystemTime};

use super::FakeHost;
use crate::Clock;

impl Clock for FakeHost {
    fn now(&self) -> SystemTime {
        self.state().now
    }
}

impl FakeHost {
    /// Moves the fake clock forward.
    pub fn advance(&self, by: Duration) {
        self.state().now += by;
    }
}
