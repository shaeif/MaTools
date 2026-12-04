use std::time::SystemTime;

use super::WindowsHost;
use crate::Clock;

impl Clock for WindowsHost {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }

    fn utc_offset_seconds(&self) -> i32 {
        use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
        /// GetTimeZoneInformation's answer while daylight saving is on.
        const TIME_ZONE_ID_DAYLIGHT: u32 = 2;
        let mut zone = TIME_ZONE_INFORMATION::default();
        // Bias is minutes to add to local time to get UTC.
        let which = unsafe { GetTimeZoneInformation(&mut zone) };
        let extra = if which == TIME_ZONE_ID_DAYLIGHT {
            zone.DaylightBias
        } else {
            zone.StandardBias
        };
        -(zone.Bias + extra) * 60
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_offset_is_a_whole_number_of_quarter_hours_within_a_day() {
        let offset = WindowsHost::new().utc_offset_seconds();
        assert!(offset.abs() <= 14 * 3600);
        assert_eq!(offset % 900, 0);
    }
}
