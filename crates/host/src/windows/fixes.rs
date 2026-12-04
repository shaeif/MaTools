//! Network fixes: the ARP cache through `FlushIpNetTable2`; the DNS cache
//! and the network reset through the tools Windows ships for them
//! (`ipconfig`, `netsh`), as the resolver cache has no public flush call.

use std::io;
use std::os::windows::process::CommandExt;
use std::process::Command;

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::NetworkManagement::IpHelper::FlushIpNetTable2;
use windows::Win32::Networking::WinSock::AF_INET;

use super::WindowsHost;
use crate::Fixes;

impl Fixes for WindowsHost {
    fn flush_dns(&self) -> io::Result<()> {
        run("ipconfig", &["/flushdns"])
    }

    fn clear_arp_cache(&self) -> io::Result<()> {
        // SAFETY: plain values; interface 0 means every interface.
        let result = unsafe { FlushIpNetTable2(AF_INET, 0) };
        if result == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(result.0 as i32))
        }
    }

    fn reset_network(&self) -> io::Result<()> {
        run("netsh", &["winsock", "reset"])?;
        run("netsh", &["int", "ip", "reset"])
    }
}

/// Runs a Windows tool without a console window; a failure carries what it
/// printed.
fn run(program: &str, arguments: &[&str]) -> io::Result<()> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = Command::new(program)
        .args(arguments)
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stdout);
    Err(io::Error::other(format!(
        "{program} {}: {}",
        arguments.join(" "),
        said.trim()
    )))
}
