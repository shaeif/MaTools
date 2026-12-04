//! Seam 1: Extra IPs through the service request interface, against the
//! fake host's adapters.

use std::net::Ipv4Addr;
use std::sync::Arc;

use matools_host::adapters::{Adapter as HostAdapter, Ipv4Interface, LinkStatus};
use matools_host::fake::FakeHost;
use matools_protocol::ip_config::{
    AdapterRequest, AdaptersReply, AddAddressRequest, RemoveAddressRequest,
};
use matools_protocol::{ErrorReply, Event, Reply, Request};
use matools_service::Service;

const STATIC: &str = "{STATIC}";
const DHCP: &str = "{DHCP}";

fn ip(text: &str) -> Ipv4Addr {
    text.parse().unwrap()
}

fn interface(address: &str, prefix: u8) -> Ipv4Interface {
    Ipv4Interface {
        address: ip(address),
        prefix,
    }
}

fn adapter(id: &str, name: &str, dhcp: bool, addresses: Vec<Ipv4Interface>) -> HostAdapter {
    HostAdapter {
        id: id.into(),
        name: name.into(),
        description: format!("{name} adapter"),
        status: LinkStatus::Up,
        speed_bps: None,
        mac: None,
        dhcp,
        addresses,
        gateway: None,
        dns: Vec::new(),
        dns_automatic: false,
    }
}

fn service() -> (Arc<FakeHost>, Arc<Service>) {
    let host = Arc::new(FakeHost::new());
    host.set_adapters(vec![
        adapter(
            STATIC,
            "Ethernet 2",
            false,
            vec![interface("192.168.50.1", 24), interface("10.1.1.250", 24)],
        ),
        adapter(DHCP, "Wi-Fi", true, vec![interface("192.168.1.23", 24)]),
    ]);
    let service = Service::new(host.clone());
    (host, service)
}

async fn send(service: &Service, request: Request) -> Result<AdaptersReply, ErrorReply> {
    match service.handle(request).await? {
        Reply::IpConfigAdapters(reply) => Ok(reply),
        other => panic!("expected the adapters, got {other:?}"),
    }
}

fn add(adapter_id: &str, address: &str, prefix: u8) -> Request {
    Request::IpConfigAddAddress(AddAddressRequest {
        adapter_id: adapter_id.into(),
        address: ip(address),
        prefix,
    })
}

fn remove(adapter_id: &str, address: &str) -> Request {
    Request::IpConfigRemoveAddress(RemoveAddressRequest {
        adapter_id: adapter_id.into(),
        address: ip(address),
    })
}

fn addresses_of(reply: &AdaptersReply, id: &str) -> Vec<String> {
    reply
        .adapters
        .iter()
        .find(|a| a.id == id)
        .unwrap()
        .addresses
        .iter()
        .map(|a| format!("{}/{}", a.address, a.prefix))
        .collect()
}

#[tokio::test]
async fn an_extra_address_is_added_after_the_main_one_and_every_app_hears() {
    let (_, service) = service();
    let mut events = service.subscribe();

    let reply = send(&service, add(STATIC, "172.16.0.250", 16))
        .await
        .unwrap();

    assert_eq!(
        addresses_of(&reply, STATIC),
        ["192.168.50.1/24", "10.1.1.250/24", "172.16.0.250/16"]
    );
    assert_eq!(
        events.recv().await.unwrap(),
        Event::IpConfigAdaptersChanged(reply)
    );
}

#[tokio::test]
async fn an_extra_address_is_removed() {
    let (_, service) = service();

    let reply = send(&service, remove(STATIC, "10.1.1.250")).await.unwrap();

    assert_eq!(addresses_of(&reply, STATIC), ["192.168.50.1/24"]);
}

#[tokio::test]
async fn the_main_address_cannot_be_removed() {
    let (host, service) = service();

    let error = send(&service, remove(STATIC, "192.168.50.1"))
        .await
        .unwrap_err();

    assert_eq!(error.code, "main_address");
    assert_eq!(host.adapters_now()[0].addresses.len(), 2);
}

#[tokio::test]
async fn removing_every_extra_keeps_the_main_address() {
    let (_, service) = service();
    send(&service, add(STATIC, "172.16.0.250", 16))
        .await
        .unwrap();

    let reply = send(
        &service,
        Request::IpConfigRemoveExtraAddresses(AdapterRequest {
            adapter_id: STATIC.into(),
        }),
    )
    .await
    .unwrap();

    assert_eq!(addresses_of(&reply, STATIC), ["192.168.50.1/24"]);
}

#[tokio::test]
async fn an_adapter_on_dhcp_cannot_have_extra_addresses() {
    let (_, service) = service();

    for request in [
        add(DHCP, "192.168.0.250", 24),
        Request::IpConfigRemoveExtraAddresses(AdapterRequest {
            adapter_id: DHCP.into(),
        }),
    ] {
        assert_eq!(
            send(&service, request).await.unwrap_err().code,
            "dhcp_adapter"
        );
    }
}

#[tokio::test]
async fn what_cannot_be_added_or_removed_is_refused() {
    let (_, service) = service();

    for (request, code) in [
        (add(STATIC, "192.168.0.0", 24), "invalid_address"),
        (add(STATIC, "192.168.0.255", 24), "invalid_address"),
        (add(STATIC, "224.0.0.1", 24), "invalid_address"),
        (add(STATIC, "192.168.0.250", 0), "invalid_prefix"),
        (add(STATIC, "192.168.0.250", 33), "invalid_prefix"),
        (add(STATIC, "192.168.1.23", 24), "address_in_use"),
        (add("{GONE}", "192.168.0.250", 24), "adapter_not_found"),
        (remove(STATIC, "172.16.9.9"), "unknown_address"),
    ] {
        assert_eq!(send(&service, request).await.unwrap_err().code, code);
    }
}

#[tokio::test]
async fn a_change_windows_refuses_says_so() {
    let (host, service) = service();
    host.set_failing("add_ipv4_address");

    let error = send(&service, add(STATIC, "172.16.0.250", 16))
        .await
        .unwrap_err();

    assert_eq!(error.code, "change_failed");
}
