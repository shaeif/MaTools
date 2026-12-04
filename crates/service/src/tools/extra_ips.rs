//! Extra IPs: more fixed addresses on an adapter next to its main one.
//! Only an adapter with a fixed main address can have them; the main
//! address (listed first) is never removed here.

use std::net::Ipv4Addr;

use matools_host::adapters::Ipv4Interface as HostInterface;
use matools_netlogic::subnet::{Subnet, check_fixed_address};
use matools_protocol::ErrorReply;
use matools_protocol::ip_config::{
    Adapter, AdapterRequest, AdaptersReply, AddAddressRequest, RemoveAddressRequest,
};

use super::ip_config::{adapter_failed, adapters, announce_now, blocking, find, problem};
use crate::Service;

pub(crate) async fn add(
    service: &Service,
    request: AddAddressRequest,
) -> Result<AdaptersReply, ErrorReply> {
    if !(1..=32).contains(&request.prefix) {
        return Err(refused("invalid_prefix", "the prefix must be 1 to 32"));
    }
    let subnet = Subnet {
        address: request.address,
        prefix: request.prefix,
    };
    check_fixed_address(subnet, None).map_err(|p| refused("invalid_address", problem(p)))?;
    let adapter = fixed(service, &request.adapter_id).await?;
    let taken = adapters(service)
        .await?
        .adapters
        .iter()
        .find(|a| a.addresses.iter().any(|i| i.address == request.address))
        .map(|a| a.name.clone());
    if let Some(on) = taken {
        return Err(refused(
            "address_in_use",
            &format!("{} is already on {on}", request.address),
        ));
    }
    let host = service.host_handle();
    let id = adapter.id.clone();
    let address = HostInterface {
        address: request.address,
        prefix: request.prefix,
    };
    blocking(move || host.add_ipv4_address(&id, address))
        .await
        .map_err(|error| adapter_failed("change_failed", &adapter.id, error))?;
    tracing::info!(adapter = %adapter.name, address = %request.address, "extra address added");
    announce_now(service).await
}

pub(crate) async fn remove(
    service: &Service,
    request: RemoveAddressRequest,
) -> Result<AdaptersReply, ErrorReply> {
    let adapter = fixed(service, &request.adapter_id).await?;
    match adapter
        .addresses
        .iter()
        .position(|a| a.address == request.address)
    {
        None => Err(refused(
            "unknown_address",
            &format!("{} is not on {}", request.address, adapter.name),
        )),
        Some(0) => Err(refused(
            "main_address",
            "the main address is changed in IP Config, not removed",
        )),
        Some(_) => {
            remove_all(service, &adapter, vec![request.address]).await?;
            announce_now(service).await
        }
    }
}

pub(crate) async fn remove_extra(
    service: &Service,
    request: AdapterRequest,
) -> Result<AdaptersReply, ErrorReply> {
    let adapter = fixed(service, &request.adapter_id).await?;
    let extra = adapter
        .addresses
        .iter()
        .skip(1)
        .map(|a| a.address)
        .collect();
    remove_all(service, &adapter, extra).await?;
    announce_now(service).await
}

async fn remove_all(
    service: &Service,
    adapter: &Adapter,
    addresses: Vec<Ipv4Addr>,
) -> Result<(), ErrorReply> {
    let host = service.host_handle();
    let id = adapter.id.clone();
    let removing = addresses.clone();
    blocking(move || {
        removing
            .iter()
            .try_for_each(|&address| host.remove_ipv4_address(&id, address))
    })
    .await
    .map_err(|error| adapter_failed("change_failed", &adapter.id, error))?;
    tracing::info!(adapter = %adapter.name, ?addresses, "extra addresses removed");
    Ok(())
}

/// The adapter, if it has a fixed main address.
async fn fixed(service: &Service, adapter_id: &str) -> Result<Adapter, ErrorReply> {
    let adapter = find(service, adapter_id).await?;
    if adapter.dhcp {
        return Err(refused(
            "dhcp_adapter",
            &format!("{} gets its address from DHCP", adapter.name),
        ));
    }
    Ok(adapter)
}

fn refused(code: &str, detail: &str) -> ErrorReply {
    ErrorReply {
        code: code.into(),
        detail: detail.into(),
    }
}
