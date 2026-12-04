use std::time::{Duration, SystemTime};

use super::FakeHost;
use crate::Clock;

impl Clock for FakeHost {
    fn now(&self) -> SystemTime {
        self.state().now
    }

    fn utc_offset_seconds(&self) -> i32 {
        self.state().utc_offset_seconds
    }
}

impl FakeHost {
    /// Moves the fake clock forward.
    pub fn advance(&self, by: Duration) {
        self.state().now += by;
    }

    /// Puts the PC in a time zone this many seconds ahead of UTC (0 at
    /// first).
    pub fn set_utc_offset(&self, seconds: i32) {
        self.state().utc_offset_seconds = seconds;
    }
}
