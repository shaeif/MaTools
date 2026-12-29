//! Wi-Fi: the connection and the networks around, read from the host's
//! first Wi-Fi adapter. The networks are grouped by name and band, keeping
//! the strongest access point. A watcher looks every few seconds and tells
//! the apps when anything changed.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use matools_host::wifi::{WifiBss, WifiSecurity, WifiStatus};
use matools_netlogic::wifi::channel;
use matools_protocol::wifi::{
    Connection, Network, PasswordReply, SCAN_MS, Security, WATCH_EVERY_MS, WifiState,
};
use matools_protocol::{ErrorReply, Event};

use super::ip_config::blocking;
use crate::Service;

/// What the apps were last told.
#[derive(Default)]
pub(crate) struct State {
    last: Mutex<Option<WifiState>>,
    /// The log says that Windows refuses the location.
    refusal_noted: AtomicBool,
}

pub(crate) async fn state(service: &Service) -> Result<WifiState, ErrorReply> {
    let now = read(service).await;
    let refused = matches!(&now, Err(error) if error.code == "location_denied");
    if service.wifi.refusal_noted.swap(refused, Ordering::Relaxed) != refused {
        if refused {
            tracing::warn!("Windows does not let MaTools use the location, so not see the Wi-Fi");
        } else {
            tracing::info!("the Wi-Fi can be read again");
        }
    }
    let now = now?;
    announce_if_changed(service, &now);
    Ok(now)
}

pub(crate) async fn scan(service: &Service) -> Result<WifiState, ErrorReply> {
    let host = service.host_handle();
    blocking(move || host.wifi_scan()).await.map_err(unread)?;
    tokio::time::sleep(Duration::from_millis(SCAN_MS)).await;
    state(service).await
}

pub(crate) async fn password(service: &Service) -> Result<PasswordReply, ErrorReply> {
    let host = service.host_handle();
    let status = blocking(move || host.wifi_status()).await.map_err(failed)?;
    let Some(status) = status else {
        return Err(no_wifi());
    };
    let Some(link) = status.link else {
        return Err(ErrorReply {
            code: "not_connected".into(),
            detail: "the PC is not connected to a Wi-Fi network".into(),
        });
    };
    let host = service.host_handle();
    let profile = link.profile.clone();
    match blocking(move || host.wifi_key(&profile)).await {
        Ok(password) => Ok(PasswordReply {
            ssid: link.ssid,
            password,
        }),
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => Err(ErrorReply {
            code: "password_hidden".into(),
            detail: error.to_string(),
        }),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Err(ErrorReply {
            code: "no_saved_password".into(),
            detail: format!("no profile is saved for {}", link.ssid),
        }),
        Err(error) => Err(failed(error)),
    }
}

pub(crate) async fn disconnect(service: &Service) -> Result<WifiState, ErrorReply> {
    let host = service.host_handle();
    let status = blocking(move || host.wifi_status()).await.map_err(failed)?;
    if status.is_none() {
        return Err(no_wifi());
    }
    let host = service.host_handle();
    blocking(move || host.wifi_disconnect())
        .await
        .map_err(failed)?;
    tracing::info!("left the Wi-Fi network");
    state(service).await
}

/// Looks at the Wi-Fi every few seconds; stops when the service is dropped.
pub(crate) fn watch(service: &Arc<Service>) {
    let service: Weak<Service> = Arc::downgrade(service);
    tokio::spawn(async move {
        let mut ticks = tokio::time::interval(Duration::from_millis(WATCH_EVERY_MS));
        loop {
            ticks.tick().await;
            let Some(service) = service.upgrade() else {
                return;
            };
            // Windows asks the user for the location at the first look, so
            // wait until an app shows the Wi-Fi.
            if service.wifi.last.lock().expect("wifi").is_none() {
                continue;
            }
            if let Ok(now) = read(&service).await {
                announce_if_changed(&service, &now);
            }
        }
    });
}

async fn read(service: &Service) -> Result<WifiState, ErrorReply> {
    let host = service.host_handle();
    let (status, heard) = blocking(move || {
        let status = host.wifi_status()?;
        let heard = match status {
            Some(_) => host.wifi_networks()?,
            None => Vec::new(),
        };
        Ok((status, heard))
    })
    .await
    .map_err(unread)?;
    Ok(build(status, heard))
}

/// Publishes the state if it differs from what the apps were last told
/// (the first reading is only remembered).
fn announce_if_changed(service: &Service, now: &WifiState) {
    let mut last = service.wifi.last.lock().expect("wifi");
    let changed = last.as_ref().is_some_and(|l| l != now);
    *last = Some(now.clone());
    drop(last);
    if changed {
        service.publish(Event::WifiChanged(now.clone()));
    }
}

fn build(status: Option<WifiStatus>, heard: Vec<WifiBss>) -> WifiState {
    let Some(status) = status else {
        return WifiState {
            adapter: None,
            connection: None,
            networks: Vec::new(),
        };
    };
    let connected_bssid = status.link.as_ref().map(|l| l.bssid);
    let connection = status.link.map(|link| {
        let access_point = heard.iter().find(|b| b.bssid == link.bssid);
        Connection {
            signal: link.signal,
            frequency_mhz: access_point.map(|b| b.frequency_mhz),
            channel: access_point.and_then(|b| channel(b.frequency_mhz)),
            width_mhz: access_point.and_then(|b| b.width_mhz),
            link_mbps: link.rx_kbps / 1000,
            security: security(link.security),
            generation: link.generation,
            ssid: link.ssid,
        }
    });

    let mut networks: Vec<Network> = Vec::new();
    for bss in &heard {
        let Some(channel) = channel(bss.frequency_mhz) else {
            continue;
        };
        let connected = Some(bss.bssid) == connected_bssid;
        let network = Network {
            ssid: bss.ssid.clone(),
            signal: bss.signal,
            frequency_mhz: bss.frequency_mhz,
            channel,
            security: bss.security.map(security),
            connected,
        };
        match networks
            .iter_mut()
            .find(|n| n.ssid == bss.ssid && band(n.frequency_mhz) == band(bss.frequency_mhz))
        {
            Some(known) => {
                let was_connected = known.connected;
                if connected || (!was_connected && network.signal > known.signal) {
                    *known = network;
                }
            }
            None => networks.push(network),
        }
    }
    networks.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then(b.signal.cmp(&a.signal))
            .then(a.ssid.cmp(&b.ssid))
    });

    WifiState {
        adapter: Some(status.adapter),
        connection,
        networks,
    }
}

/// 2, 5 or 6 (GHz).
fn band(frequency_mhz: u32) -> u8 {
    match frequency_mhz {
        ..5000 => 2,
        5000..5925 => 5,
        _ => 6,
    }
}

fn security(kind: WifiSecurity) -> Security {
    match kind {
        WifiSecurity::Open => Security::Open,
        WifiSecurity::Wep => Security::Wep,
        WifiSecurity::WpaPersonal => Security::WpaPersonal,
        WifiSecurity::WpaEnterprise => Security::WpaEnterprise,
        WifiSecurity::Wpa2Personal => Security::Wpa2Personal,
        WifiSecurity::Wpa2Enterprise => Security::Wpa2Enterprise,
        WifiSecurity::Wpa3Personal => Security::Wpa3Personal,
        WifiSecurity::Wpa3Enterprise => Security::Wpa3Enterprise,
        WifiSecurity::EnhancedOpen => Security::EnhancedOpen,
        WifiSecurity::Other => Security::Other,
    }
}

fn no_wifi() -> ErrorReply {
    ErrorReply {
        code: "no_wifi".into(),
        detail: "the PC has no Wi-Fi adapter".into(),
    }
}

/// Why the Wi-Fi couldn't be read. What is around tells where the PC is, so
/// Windows refuses it to apps that may not use the location.
fn unread(error: io::Error) -> ErrorReply {
    if error.kind() == io::ErrorKind::PermissionDenied {
        return ErrorReply {
            code: "location_denied".into(),
            detail: error.to_string(),
        };
    }
    failed(error)
}

fn failed(error: io::Error) -> ErrorReply {
    ErrorReply {
        code: "wifi_failed".into(),
        detail: error.to_string(),
    }
}
