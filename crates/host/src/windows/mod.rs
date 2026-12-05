//! The real host on Windows. Each area is a thin wrapper over Windows APIs,
//! one file per area; logic belongs in the service or `matools-netlogic`.

mod adapters;
mod clock;
mod files;
mod firewall;
mod fixes;
mod frames;
mod hosts_file;
mod iperf;
mod listeners;
mod probes;
mod sharing;
mod sockets;
mod storage;
pub mod users;
mod wifi;

/// The PC the service is running on.
#[derive(Debug, Default)]
pub struct WindowsHost;

impl WindowsHost {
    pub fn new() -> Self {
        WindowsHost
    }
}
