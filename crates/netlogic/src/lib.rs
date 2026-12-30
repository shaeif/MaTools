//! Pure network logic: parsing, building and calculating, with no I/O, no
//! Windows API and no UI. Examples of what belongs here: subnet maths, DHCP /
//! FTP / TFTP / syslog / CDP / LLDP message parsing and building, address pool
//! bookkeeping.
//!
//! One module per subject (e.g. `subnet.rs`, `dhcp/`). Unit tests sit next to
//! the code they test.

pub mod capture;
pub mod dhcp;
pub mod dns;
pub mod ftp;
pub mod hosts;
pub mod html;
pub mod http;
pub mod iperf;
pub mod neighbors;
pub mod netbios;
pub mod oui;
pub mod ports;
pub mod scan;
pub mod subnet;
pub mod syslog;
pub mod syslog_files;
pub mod tftp;
pub mod wifi;
pub mod wol;
