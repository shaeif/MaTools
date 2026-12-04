//! Opening a found device (IP Scanner): its web page in the default
//! browser, an SSH session in a terminal, or Remote Desktop. Addresses must
//! be IP addresses, so nothing a widget sends can become a command.

use std::net::IpAddr;
use std::os::windows::process::CommandExt;
use std::process::Command;

use serde::Deserialize;

/// Mirrors `DeviceOpen` in `app/src/lib/window/widget-window.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum DeviceOpen {
    Browser {
        address: IpAddr,
        port: u16,
        secure: bool,
    },
    Ssh {
        address: IpAddr,
    },
    Rdp {
        address: IpAddr,
    },
}

/// Starts a new console for a program that runs in one (ssh).
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

#[tauri::command]
pub fn open_device(open: DeviceOpen) -> Result<(), String> {
    let result = match &open {
        DeviceOpen::Browser { .. } => Command::new("explorer.exe").arg(url(&open)).spawn(),
        DeviceOpen::Ssh { address } => Command::new("wt.exe")
            .args(["ssh", &address.to_string()])
            .spawn()
            .or_else(|_| {
                Command::new("ssh.exe")
                    .arg(address.to_string())
                    .creation_flags(CREATE_NEW_CONSOLE)
                    .spawn()
            }),
        DeviceOpen::Rdp { address } => Command::new("mstsc.exe")
            .arg(format!("/v:{}", host(*address)))
            .spawn(),
    };
    result.map(|_| ()).map_err(|error| error.to_string())
}

/// `http://192.168.1.20/`, `https://[fe80::1]:8443/`.
fn url(open: &DeviceOpen) -> String {
    let DeviceOpen::Browser {
        address,
        port,
        secure,
    } = *open
    else {
        return String::new();
    };
    let scheme = if secure { "https" } else { "http" };
    let default = if secure { 443 } else { 80 };
    let port = if port == default {
        String::new()
    } else {
        format!(":{port}")
    };
    format!("{scheme}://{}{port}/", host(address))
}

fn host(address: IpAddr) -> String {
    match address {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => format!("[{v6}]"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn browser(address: &str, port: u16, secure: bool) -> DeviceOpen {
        DeviceOpen::Browser {
            address: address.parse().unwrap(),
            port,
            secure,
        }
    }

    #[test]
    fn web_pages_open_at_the_device_address_and_port() {
        assert_eq!(
            url(&browser("192.168.1.20", 80, false)),
            "http://192.168.1.20/"
        );
        assert_eq!(
            url(&browser("192.168.1.20", 443, true)),
            "https://192.168.1.20/"
        );
        assert_eq!(
            url(&browser("10.0.0.5", 8080, false)),
            "http://10.0.0.5:8080/"
        );
        assert_eq!(
            url(&browser("fe80::1", 8443, true)),
            "https://[fe80::1]:8443/"
        );
    }

    #[test]
    fn widgets_send_what_to_open_as_kind_and_address() {
        let open: DeviceOpen =
            serde_json::from_str(r#"{"kind":"rdp","address":"192.168.1.20"}"#).unwrap();
        assert_eq!(
            open,
            DeviceOpen::Rdp {
                address: "192.168.1.20".parse().unwrap()
            }
        );
        assert!(
            serde_json::from_str::<DeviceOpen>(r#"{"kind":"ssh","address":"x & calc"}"#).is_err(),
            "only IP addresses"
        );
    }
}
