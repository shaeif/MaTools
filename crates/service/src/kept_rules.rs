//! The firewall rules a user keeps, Allow ping and the ports opened in
//! Quick Actions, exist only while the service runs: put away when it
//! stops, put back when it starts. The service starts with Windows, so for
//! the user nothing changes; but uninstalling the Store version, which only
//! stops the service (an MSIX package runs no uninstall step), leaves none
//! of them behind. The servers' own rules go with their servers
//! ([`crate::Service::stop_servers`]).

use matools_protocol::firewall::{ClosePort, OpenPort, PingSettings};
use serde::{Deserialize, Serialize};

use crate::Service;
use crate::tools::{firewall, ping};

pub(crate) const DOCUMENT: &str = "kept_rules";

#[derive(Debug, Default, Serialize, Deserialize)]
struct Kept {
    version: u32,
    /// Allow ping as it was, if it was on.
    ping: Option<PingSettings>,
    ports: Vec<OpenPort>,
}

/// Notes the kept rules, then removes them. If the note can't be saved, the
/// rules stay: losing a user's rules would be worse than leaving them.
pub(crate) async fn put_away(service: &Service) {
    let ping = ping::get(service)
        .await
        .ok()
        .filter(|settings| settings.allowed);
    let ports = firewall::state(service)
        .await
        .map(|state| state.open_ports)
        .unwrap_or_default();
    if ping.is_none() && ports.is_empty() {
        return;
    }
    let kept = Kept {
        version: 1,
        ping,
        ports: ports.clone(),
    };
    let document = serde_json::to_string_pretty(&kept).expect("kept rules serialise");
    if let Err(error) = service.host().save(DOCUMENT, &document) {
        tracing::warn!(%error, "could not note the kept firewall rules; leaving them");
        return;
    }
    if let Some(settings) = ping {
        let off = PingSettings {
            allowed: false,
            ..settings
        };
        if let Err(error) = ping::set(service, off).await {
            tracing::warn!(code = %error.code, "could not put away Allow ping");
        }
    }
    for port in ports {
        let close = ClosePort {
            protocol: port.protocol,
            port: port.port,
        };
        if let Err(error) = firewall::close_port(service, close).await {
            tracing::warn!(code = %error.code, port = port.port, "could not put away a port");
        }
    }
    tracing::info!("kept firewall rules put away while the service is stopped");
}

/// Puts back the rules noted when the service last stopped. The note is used
/// once.
pub(crate) async fn put_back(service: &Service) {
    let Some(kept) = service
        .host()
        .load(DOCUMENT)
        .ok()
        .flatten()
        .and_then(|document| serde_json::from_str::<Kept>(&document).ok())
    else {
        return;
    };
    if kept.ping.is_none() && kept.ports.is_empty() {
        return;
    }
    if let Err(error) = service.host().save(DOCUMENT, "{}") {
        tracing::warn!(%error, "could not clear the kept firewall rules note");
    }
    if let Some(settings) = kept.ping
        && let Err(error) = ping::set(service, settings).await
    {
        tracing::warn!(code = %error.code, "could not put back Allow ping");
    }
    for port in kept.ports {
        let number = port.port;
        if let Err(error) = firewall::open_port(service, port).await {
            tracing::warn!(code = %error.code, port = number, "could not put back a port");
        }
    }
    tracing::info!("kept firewall rules put back");
}
