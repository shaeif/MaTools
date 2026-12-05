//! IP Config: the PC's adapters and their address settings, changes to
//! them, and an event whenever they change.

use std::io;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use matools_host::adapters::{
    Adapter as HostAdapter, AddressSettings as HostAddress, DnsSettings,
    Ipv4Interface as HostInterface, Ipv4Settings, LinkStatus,
};
use matools_netlogic::subnet::{self, FixedAddressProblem, Subnet};
use matools_protocol::ip_config::{
    Adapter, AdapterRequest, AdaptersReply, AddressCheck, AddressSettings, ApplyRequest,
    CheckAddressReply, CheckAddressRequest, Ipv4Interface,
};
use matools_protocol::{ErrorReply, Event};

use crate::Service;

/// How often the adapters are checked for changes. Windows can notify, but
/// a short poll is simpler and quick enough for a cable being plugged in.
pub(crate) const POLL_EVERY: Duration = Duration::from_secs(2);

/// What IP Config remembers between requests.
#[derive(Default)]
pub(crate) struct State {
    /// The adapters as last announced, so each change is announced once.
    announced: Mutex<Option<AdaptersReply>>,
}

pub(crate) async fn adapters(service: &Service) -> Result<AdaptersReply, ErrorReply> {
    let host = service.host_handle();
    let adapters = blocking(move || host.adapters())
        .await
        .map_err(|error| failed("adapters_unavailable", error))?;
    Ok(AdaptersReply {
        adapters: adapters.into_iter().map(adapter).collect(),
    })
}

pub(crate) async fn apply(
    service: &Service,
    request: ApplyRequest,
) -> Result<AdaptersReply, ErrorReply> {
    let settings = settings(request.address, &request.dns).map_err(|reason| ErrorReply {
        code: "invalid_settings".into(),
        detail: reason.into(),
    })?;
    let host = service.host_handle();
    let id = request.adapter_id.clone();
    blocking(move || host.set_ipv4(&id, &settings))
        .await
        .map_err(|error| adapter_failed("change_failed", &request.adapter_id, error))?;
    tracing::info!(adapter = %request.adapter_id, address = ?request.address, "address settings changed");
    announce_now(service).await
}

pub(crate) async fn renew(
    service: &Service,
    request: AdapterRequest,
) -> Result<AdaptersReply, ErrorReply> {
    let adapter = find(service, &request.adapter_id).await?;
    if !adapter.dhcp {
        return Err(ErrorReply {
            code: "not_dhcp".into(),
            detail: format!("{} has a fixed address", adapter.name),
        });
    }
    if !adapter.connected {
        return Err(ErrorReply {
            code: "no_link".into(),
            detail: format!("{} has no link", adapter.name),
        });
    }
    let host = service.host_handle();
    let id = request.adapter_id.clone();
    blocking(move || host.renew_lease(&id))
        .await
        .map_err(|error| adapter_failed("renew_failed", &request.adapter_id, error))?;
    announce_now(service).await
}

pub(crate) async fn check_address(
    service: &Service,
    request: CheckAddressRequest,
) -> Result<CheckAddressReply, ErrorReply> {
    let adapter = find(service, &request.adapter_id).await?;
    let own = adapter
        .addresses
        .iter()
        .any(|a| a.address == request.address);
    let on_link = adapter.addresses.iter().any(|a| {
        Subnet {
            address: a.address,
            prefix: a.prefix,
        }
        .contains(request.address)
    });
    let result = if own {
        AddressCheck::Free
    } else if !on_link {
        AddressCheck::NotChecked
    } else {
        let host = service.host_handle();
        let (id, address) = (request.adapter_id.clone(), request.address);
        match blocking(move || host.address_answers(&id, address)).await {
            Ok(true) => AddressCheck::InUse,
            Ok(false) => AddressCheck::Free,
            Err(error) => {
                tracing::warn!(%error, "could not check whether the address is in use");
                AddressCheck::NotChecked
            }
        }
    };
    Ok(CheckAddressReply { result })
}

/// The host's settings for an address and DNS choice, or why they can't
/// work.
pub(crate) fn settings(
    address: AddressSettings,
    dns: &Option<Vec<std::net::Ipv4Addr>>,
) -> Result<Ipv4Settings, &'static str> {
    let requested = address;
    let address = match requested {
        AddressSettings::Dhcp => HostAddress::Dhcp,
        AddressSettings::Static {
            address,
            prefix,
            gateway,
        } => {
            if prefix == 0 || prefix > 32 {
                return Err("the prefix must be 1 to 32");
            }
            subnet::check_fixed_address(Subnet { address, prefix }, gateway).map_err(problem)?;
            HostAddress::Static {
                address: HostInterface { address, prefix },
                gateway,
            }
        }
    };
    let dns = match (dns, requested) {
        (None, AddressSettings::Dhcp) => DnsSettings::Automatic,
        (None, AddressSettings::Static { .. }) => {
            return Err("a fixed address needs its DNS servers typed in");
        }
        (Some(servers), _) => {
            if !servers.iter().all(|&s| subnet::is_host_address(s)) {
                return Err("a DNS server address is not usable");
            }
            DnsSettings::Manual(servers.clone())
        }
    };
    Ok(Ipv4Settings { address, dns })
}

pub(crate) fn problem(problem: FixedAddressProblem) -> &'static str {
    match problem {
        FixedAddressProblem::NotAHostAddress => "the address is not usable for a PC",
        FixedAddressProblem::NetworkAddress => "the address is its subnet's network address",
        FixedAddressProblem::BroadcastAddress => "the address is its subnet's broadcast address",
        FixedAddressProblem::GatewayNotAHostAddress => "the gateway address is not usable",
        FixedAddressProblem::GatewayOutsideSubnet => "the gateway is outside the subnet",
        FixedAddressProblem::GatewayIsTheAddress => "the gateway is the adapter's own address",
    }
}

pub(crate) async fn find(service: &Service, adapter_id: &str) -> Result<Adapter, ErrorReply> {
    adapters(service)
        .await?
        .adapters
        .into_iter()
        .find(|a| a.id == adapter_id)
        .ok_or_else(|| ErrorReply {
            code: "adapter_not_found".into(),
            detail: format!("no adapter {adapter_id}"),
        })
}

/// An error from a change to one adapter: `adapter_not_found` if it's gone,
/// else `code`.
pub(crate) fn adapter_failed(code: &str, adapter_id: &str, error: io::Error) -> ErrorReply {
    if error.kind() == io::ErrorKind::NotFound {
        return ErrorReply {
            code: "adapter_not_found".into(),
            detail: format!("no adapter {adapter_id}"),
        };
    }
    tracing::warn!(%error, adapter = adapter_id, code, "adapter change failed");
    failed(code, error)
}

fn failed(code: &str, error: io::Error) -> ErrorReply {
    ErrorReply {
        code: code.into(),
        detail: error.to_string(),
    }
}

/// Runs a host call off the async runtime: adapter calls can take seconds.
pub(crate) async fn blocking<T: Send + 'static>(
    call: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    tokio::task::spawn_blocking(call)
        .await
        .unwrap_or_else(|error| Err(io::Error::other(error)))
}

/// Reads the adapters after a change and tells the apps straight away.
pub(crate) async fn announce_now(service: &Service) -> Result<AdaptersReply, ErrorReply> {
    let now = adapters(service).await?;
    announce_if_changed(service, &now);
    Ok(now)
}

/// Publishes the adapters unless they were announced like this already.
fn announce_if_changed(service: &Service, now: &AdaptersReply) {
    let mut announced = service.ip_config.announced.lock().expect("ip config state");
    if announced.as_ref() != Some(now) {
        service.publish(Event::IpConfigAdaptersChanged(now.clone()));
        *announced = Some(now.clone());
    }
}

/// Publishes [`Event::IpConfigAdaptersChanged`] whenever the adapters differ
/// from the last announcement. Stops when the service is dropped.
pub(crate) fn watch(service: &Arc<Service>) {
    // The starting point, taken now so a change right after counts.
    if let Ok(adapters) = service.host().adapters() {
        let now = AdaptersReply {
            adapters: adapters.into_iter().map(adapter).collect(),
        };
        *service.ip_config.announced.lock().expect("ip config state") = Some(now);
    }
    let service: Weak<Service> = Arc::downgrade(service);
    tokio::spawn(async move {
        let mut ticks =
            tokio::time::interval_at(tokio::time::Instant::now() + POLL_EVERY, POLL_EVERY);
        loop {
            ticks.tick().await;
            let Some(service) = service.upgrade() else {
                return;
            };
            match adapters(&service).await {
                Ok(now) => announce_if_changed(&service, &now),
                Err(error) => {
                    tracing::warn!(detail = %error.detail, "could not read the adapters");
                }
            }
        }
    });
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
