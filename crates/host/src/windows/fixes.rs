//! Network fixes: the ARP cache through `FlushIpNetTable2`; the DNS cache
//! and the network reset through the tools Windows ships for them
//! (`ipconfig`, `netsh`), as the resolver cache has no public flush call.

use std::io;
use std::os::windows::process::CommandExt;
use std::process::Command;

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::NetworkManagement::IpHelper::FlushIpNetTable2;
use windows::Win32::Networking::WinSock::AF_INET;

use super::{WindowsHost, elevated};
use crate::Fixes;
use crate::elevation::{Script, system_program};

impl Fixes for WindowsHost {
    fn flush_dns(&self) -> io::Result<()> {
        if self.asks {
            let mut script = Script::new();
            script.run("ipconfig", &["/flushdns"]);
            return elevated::run(&script);
        }
        run("ipconfig", &["/flushdns"])
    }

    fn clear_arp_cache(&self) -> io::Result<()> {
        if self.asks {
            let mut script = Script::new();
            script.run("netsh", &["interface", "ipv4", "delete", "arpcache"]);
            return elevated::run(&script);
        }
        // SAFETY: plain values; interface 0 means every interface.
        let result = unsafe { FlushIpNetTable2(AF_INET, 0) };
        if result == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(result.0 as i32))
        }
    }

    fn reset_network(&self) -> io::Result<()> {
        if self.asks {
            let mut script = Script::new();
            script.run("netsh", &["winsock", "reset"]).step(
                "netsh int ip reset",
                // As `ip_reset_outcome`: one refused item is harmless.
                format!(
                    "$o=& {} int ip reset;if($LASTEXITCODE -ne 0 -and \
                     ($o -join ' ') -notmatch 'Restart the computer'){{throw 'failed'}}",
                    system_program("netsh")
                ),
            );
            return elevated::run(&script);
        }
        run("netsh", &["winsock", "reset"])?;
        let (success, said) = output("netsh", &["int", "ip", "reset"])?;
        let denied = ip_reset_outcome(success, &said)?;
        if !denied.is_empty() {
            tracing::warn!(
                items = ?denied,
                "the network reset is done, but Windows kept some items as they were"
            );
        }
        Ok(())
    }
}

/// What `netsh int ip reset` (exit status and output) amounts to: the items
/// Windows refused, if it still finished and asks for a restart. One item is
/// "Access is denied" on many PCs, even for an administrator, and harmless.
fn ip_reset_outcome(success: bool, said: &str) -> io::Result<Vec<String>> {
    let lines: Vec<&str> = said
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let denied = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.ends_with("failed."))
        .map(|(index, line)| match lines.get(index + 1) {
            Some(why) if !why.starts_with("Resetting") => format!("{line} {why}"),
            _ => (*line).to_owned(),
        })
        .collect();
    let finished = lines
        .iter()
        .any(|line| line.starts_with("Restart the computer"));
    if success || finished {
        Ok(denied)
    } else {
        Err(io::Error::other(format!(
            "netsh int ip reset: {}",
            lines.join(" | ")
        )))
    }
}

/// Runs a Windows tool without a console window; a failure carries what it
/// printed.
fn run(program: &str, arguments: &[&str]) -> io::Result<()> {
    let (success, said) = output(program, arguments)?;
    if success {
        return Ok(());
    }
    Err(io::Error::other(format!(
        "{program} {}: {}",
        arguments.join(" "),
        said.trim()
    )))
}

/// Runs a Windows tool without a console window: whether it succeeded, and
/// what it printed.
fn output(program: &str, arguments: &[&str]) -> io::Result<(bool, String)> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = Command::new(super::system_tool(program))
        .args(arguments)
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    Ok((
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAID: &str = "Resetting Global, OK!\r\nResetting , failed.\r\nAccess is denied.\r\n\r\nResetting , OK!\r\nRestart the computer to complete this action.\r\n";

    #[test]
    fn an_ip_reset_that_asks_for_a_restart_is_done_even_with_a_denied_item() {
        assert_eq!(
            ip_reset_outcome(false, SAID).unwrap(),
            ["Resetting , failed. Access is denied."]
        );
        assert_eq!(
            ip_reset_outcome(true, "Resetting Global, OK!\r\n").unwrap(),
            Vec::<String>::new()
        );
    }

    #[test]
    fn an_ip_reset_that_failed_outright_is_an_error() {
        let error =
            ip_reset_outcome(false, "The requested operation requires elevation.\r\n").unwrap_err();
        assert!(error.to_string().contains("requires elevation"), "{error}");
    }
}
