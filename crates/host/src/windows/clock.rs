use std::time::SystemTime;

use super::WindowsHost;
use crate::Clock;

impl Clock for WindowsHost {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}
