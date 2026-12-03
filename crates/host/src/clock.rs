//! Wall-clock time.

use std::time::SystemTime;

pub trait Clock {
    /// The current time.
    fn now(&self) -> SystemTime;
}
