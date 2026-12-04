//! Seam 1: Quick Actions' network fixes through the service request
//! interface, against the fake host.

use std::net::Ipv4Addr;
use std::sync::Arc;

use matools_host::adapters::{Adapter, Ipv4Interface, LinkStatus};
use matools_host::fake::FakeHost;
use matools_protocol::quick::{Fix, FixReply, FixRequest};
use matools_protocol::{ErrorReply, Reply, Request};
use matools_service::Service;

fn adapter(id: &str, name: &str, dhcp: bool, status: LinkStatus) -> Adapter {
    Adapter {
        id: id.into(),
        name: name.into(),
        description: format!("{name} adapter"),
        status,
        speed_bps: None,
        mac: None,
        dhcp,
        addresses: vec![Ipv4Interface {
            address: Ipv4Addr::new(192, 168, 1, 23),
            prefix: 24,
        }],
        gateway: None,
        dns: Vec::new(),
        dns_automatic: true,
    }
}

async fn fix(service: &Service, fix: Fix) -> Result<FixReply, ErrorReply> {
    match service
        .handle(Request::QuickFix(FixRequest { fix }))
        .await?
    {
        Reply::QuickFixed(reply) => Ok(reply),
        other => panic!("expected a fix reply, got {other:?}"),
    }
}

#[tokio::test]
async fn each_fix_runs_its_host_operation() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());

    for kind in [Fix::FlushDns, Fix::ClearArp, Fix::ResetNetwork] {
        let reply = fix(&service, kind).await.unwrap();
        assert_eq!(reply.fix, kind);
        assert_eq!(reply.restart_needed, kind == Fix::ResetNetwork);
    }

    assert_eq!(
        host.recorded_fixes(),
        ["flush_dns", "clear_arp_cache", "reset_network"]
    );
}

#[tokio::test]
async fn renewing_releases_then_renews_every_connected_dhcp_adapter() {
    let host = Arc::new(FakeHost::new());
    host.set_adapters(vec![
        adapter("eth", "Ethernet", true, LinkStatus::Up),
        adapter("fixed", "Lab", false, LinkStatus::Up),
        adapter("unplugged", "Ethernet 2", true, LinkStatus::Down),
        adapter("wifi", "Wi-Fi", true, LinkStatus::Up),
    ]);
    let service = Service::new(host.clone());

    let reply = fix(&service, Fix::RenewDhcp).await.unwrap();

    assert_eq!(reply.adapters, ["Ethernet", "Wi-Fi"]);
    assert_eq!(host.recorded_releases(), ["eth", "wifi"]);
    assert_eq!(host.recorded_renewals(), ["eth", "wifi"]);
}

#[tokio::test]
async fn renewing_without_a_dhcp_adapter_is_refused() {
    let host = Arc::new(FakeHost::new());
    host.set_adapters(vec![adapter("fixed", "Lab", false, LinkStatus::Up)]);
    let service = Service::new(host.clone());

    let error = fix(&service, Fix::RenewDhcp).await.unwrap_err();

    assert_eq!(error.code, "no_dhcp_adapter");
    assert!(host.recorded_releases().is_empty());
}

#[tokio::test]
async fn a_fix_that_fails_says_why() {
    let host = Arc::new(FakeHost::new());
    host.set_adapters(vec![adapter("wifi", "Wi-Fi", true, LinkStatus::Up)]);
    host.set_failing("clear_arp_cache");
    host.set_failing("renew_lease");
    let service = Service::new(host.clone());

    let arp = fix(&service, Fix::ClearArp).await.unwrap_err();
    let renew = fix(&service, Fix::RenewDhcp).await.unwrap_err();

    assert_eq!(arp.code, "fix_failed");
    assert!(
        arp.detail.contains("clear_arp_cache failed"),
        "{}",
        arp.detail
    );
    assert_eq!(renew.code, "renew_failed");
    assert!(renew.detail.starts_with("Wi-Fi: "), "{}", renew.detail);
    assert!(host.recorded_fixes().is_empty());
}
