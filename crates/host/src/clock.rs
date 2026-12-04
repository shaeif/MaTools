//! Wall-clock time.

use std::time::SystemTime;

pub trait Clock {
    /// The current time.
    fn now(&self) -> SystemTime;

    /// How far the PC's clock (local time, with daylight saving) is ahead
    /// of UTC now, in seconds; negative west of Greenwich.
    fn utc_offset_seconds(&self) -> i32;
}
