//! Request handling for the tools, one module per tool (e.g. `ping.rs`,
//! `dhcp_server.rs`). Each module exposes functions that take `&Service` and
//! the request's parameters and return its reply; `Service::handle` routes to
//! them.

pub mod capture;
pub mod dhcp;
pub mod dns;
pub mod extra_ips;
pub mod firewall;
pub mod hosts;
pub mod ip_config;
pub mod neighbors;
pub mod ping;
pub mod pings;
pub mod ports;
pub mod presets;
pub mod quick;
pub mod routing;
pub mod rules;
pub mod scanner;
pub mod sharing;
pub mod speed;
pub mod syslog;
pub mod tftp;
pub mod trace;
pub mod traffic;
pub mod wifi;
pub mod wol;
