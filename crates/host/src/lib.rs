//! The host interface: everything the MaTools Service reads from or changes on
//! the PC (clock, adapters, firewall, network traffic, ...).
//!
//! Each area is its own trait in its own module (see [`clock`]). [`Host`]
//! bundles them, so request handlers take one `&dyn Host`.
//!
//! Two implementations:
//! - [`fake::FakeHost`] (feature `fake`): in memory, scriptable, records what
//!   was asked of it. Used by every service test.
//! - [`windows::WindowsHost`] (Windows only): the real thing, kept thin.

pub mod adapters;
pub mod clock;
pub mod elevation;
pub mod files;
pub mod firewall;
pub mod fixes;
pub mod frames;
pub mod hosts_file;
pub mod iperf;
pub mod listeners;
pub mod probes;
pub mod routing;
pub mod sharing;
pub mod sockets;
pub mod storage;
pub mod users;
pub mod wifi;

#[cfg(feature = "fake")]
pub mod fake;

#[cfg(windows)]
pub mod windows;

pub use adapters::Adapters;
pub use clock::Clock;
pub use files::{Files, NewFile};
pub use firewall::Firewall;
pub use fixes::Fixes;
pub use frames::Frames;
pub use hosts_file::HostsFile;
pub use iperf::Iperf;
pub use listeners::Listeners;
pub use probes::Probes;
pub use routing::Routing;
pub use sharing::Sharing;
pub use sockets::Sockets;
pub use storage::Storage;
pub use users::{Rights, User, Users};
pub use wifi::Wifi;

/// Everything the service needs from the PC.
///
/// To add an area: write its trait in a new module, add it to the bounds
/// here, and implement it for [`fake::FakeHost`] and [`windows::WindowsHost`].
pub trait Host:
    Adapters
    + Clock
    + Files
    + Firewall
    + Fixes
    + Frames
    + HostsFile
    + Iperf
    + Listeners
    + Probes
    + Routing
    + Sharing
    + Sockets
    + Storage
    + Users
    + Wifi
    + Send
    + Sync
    + 'static
{
}

impl<T> Host for T where
    T: Adapters
        + Clock
        + Files
        + Firewall
        + Fixes
        + Frames
        + HostsFile
        + Iperf
        + Listeners
        + Probes
        + Routing
        + Sharing
        + Sockets
        + Storage
        + Users
        + Wifi
        + Send
        + Sync
        + 'static
{
}
