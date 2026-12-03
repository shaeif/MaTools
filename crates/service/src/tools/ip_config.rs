//! IP Config: the PC's adapters and their address settings, and an event
//! whenever they change.

use std::sync::{Arc, Weak};
use std::time::Duration;

use matools_host::adapters::{Adapter as HostAdapter, LinkStatus};
use matools_protocol::ip_config::{Adapter, AdaptersReply, Ipv4Interface};
use matools_protocol::{ErrorReply, Event};

use crate::Service;

/// How often the adapters are checked for changes. Windows can notify, but
/// a short poll is simpler and quick enough for a cable being plugged in.
pub(crate) const POLL_EVERY: Duration = Duration::from_secs(2);

pub(crate) fn adapters(service: &Service) -> Result<AdaptersReply, ErrorReply> {
    let adapters = service.host().adapters().map_err(|error| ErrorReply {
        code: "adapters_unavailable".into(),
        detail: error.to_string(),
    })?;
    Ok(AdaptersReply {
        adapters: adapters.into_iter().map(adapter).collect(),
    })
}

fn adapter(host: HostAdapter) -> Adapter {
    Adapter {
        id: host.id,
        name: host.name,
        description: host.description,
        connected: host.status == LinkStatus::Up,
        speed_bps: host.speed_bps,
        mac: host.mac,
        dhcp: host.dhcp,
        addresses: host
            .addresses
            .into_iter()
            .map(|a| Ipv4Interface {
                address: a.address,
                prefix: a.prefix,
            })
            .collect(),
        gateway: host.gateway,
        dns: host.dns,
        dns_automatic: host.dns_automatic,
    }
}

/// Publishes [`Event::IpConfigAdaptersChanged`] whenever the adapters differ
/// from the last look. Stops when the service is dropped.
pub(crate) fn watch(service: &Arc<Service>) {
    let mut last = adapters(service).ok();
    let service: Weak<Service> = Arc::downgrade(service);
    tokio::spawn(async move {
        let mut ticks =
            tokio::time::interval_at(tokio::time::Instant::now() + POLL_EVERY, POLL_EVERY);
        loop {
            ticks.tick().await;
            let Some(service) = service.upgrade() else {
                return;
            };
            let now = match adapters(&service) {
                Ok(now) => now,
                Err(error) => {
                    tracing::warn!(detail = %error.detail, "could not read the adapters");
                    continue;
                }
            };
            if last.as_ref() != Some(&now) {
                service.publish(Event::IpConfigAdaptersChanged(now.clone()));
                last = Some(now);
            }
        }
    });
}
