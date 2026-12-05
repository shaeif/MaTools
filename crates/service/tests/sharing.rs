//! Seam 1: Internet Sharing through the service request interface, against
//! the fake host's sharing, adapters and DHCP Server.

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use matools_host::Sharing;
use matools_host::adapters::{Adapter as HostAdapter, Ipv4Interface, LinkStatus};
use matools_host::fake::FakeHost;
use matools_host::sharing::SharingStatus;
use matools_protocol::dhcp::{DhcpSettings, DhcpState};
use matools_protocol::sharing::{SHARED_ADDRESS, SharingState, StartRequest};
use matools_protocol::{ErrorReply, Event, Reply, Request};
use matools_service::Service;

const WIFI: &str = "{11111111-1111-1111-1111-111111111111}";
const LAB: &str = "{22222222-2222-2222-2222-222222222222}";
const LAB_ADDRESS: Ipv4Addr = Ipv4Addr::new(192, 168, 50, 1);

fn adapter(id: &str, name: &str, address: Ipv4Addr, dhcp: bool) -> HostAdapter {
    HostAdapter {
        id: id.into(),
        name: name.into(),
        description: String::new(),
        status: LinkStatus::Up,
        speed_bps: Some(1_000_000_000),
        mac: None,
        dhcp,
        addresses: vec![Ipv4Interface {
            address,
            prefix: 24,
        }],
        gateway: None,
        dns: vec![Ipv4Addr::new(1, 1, 1, 1)],
        dns_automatic: dhcp,
    }
}

fn host() -> Arc<FakeHost> {
    let host = Arc::new(FakeHost::new());
    host.set_adapters(vec![
        adapter(WIFI, "Wi-Fi", Ipv4Addr::new(10, 0, 0, 42), true),
        adapter(LAB, "Ethernet 2", LAB_ADDRESS, false),
    ]);
    host
}

fn dhcp_settings() -> DhcpSettings {
    DhcpSettings {
        adapter_id: LAB.into(),
        pool_start: Ipv4Addr::new(192, 168, 50, 100),
        pool_end: Ipv4Addr::new(192, 168, 50, 200),
        prefix: 24,
        lease_seconds: 3600,
        router: Some(LAB_ADDRESS),
        dns: vec![Ipv4Addr::new(1, 1, 1, 1)],
        domain: None,
        wins: None,
        options: vec![],
        reservations: vec![],
        reserved_only: false,
        authoritative: false,
    }
}

fn new_service(host: Arc<FakeHost>) -> Arc<Service> {
    let service = Service::new(host);
    service.set_dhcp_probe_wait(Duration::from_millis(30));
    service
}

async fn sharing(service: &Service, request: Request) -> Result<SharingState, ErrorReply> {
    match service.handle(request).await? {
        Reply::SharingState(state) => Ok(state),
        other => panic!("expected the sharing state, got {other:?}"),
    }
}

async fn dhcp(service: &Service, request: Request) -> DhcpState {
    match service.handle(request).await.unwrap() {
        Reply::DhcpState(state) => state,
        other => panic!("expected the DHCP state, got {other:?}"),
    }
}

fn share(from: &str, to: &str) -> Request {
    Request::SharingStart(StartRequest {
        from: from.into(),
        to: to.into(),
    })
}

#[tokio::test]
async fn sharing_turns_on_and_off_between_the_chosen_adapters() {
    let host = host();
    let service = new_service(host.clone());
    let mut events = service.subscribe();

    let on = sharing(&service, share(WIFI, LAB)).await.unwrap();

    assert!(on.on);
    assert_eq!(on.from.as_deref(), Some(WIFI));
    assert_eq!(on.to.as_deref(), Some(LAB));
    assert_eq!(on.address, Some(LAB_ADDRESS));
    assert_eq!(
        host.sharing_status().unwrap(),
        SharingStatus {
            from: Some(WIFI.into()),
            to: Some(LAB.into())
        }
    );
    assert!(matches!(events.recv().await.unwrap(), Event::SharingChanged(s) if s.on));

    let off = sharing(&service, Request::SharingStop).await.unwrap();

    assert!(!off.on);
    assert_eq!(off.from, None);
    assert_eq!(host.sharing_status().unwrap(), SharingStatus::default());
}

#[tokio::test]
async fn a_fixed_address_on_the_shared_adapter_is_kept_while_sharing() {
    let host = host();
    let service = new_service(host.clone());

    sharing(&service, share(WIFI, LAB)).await.unwrap();

    let lab = host
        .adapters_now()
        .into_iter()
        .find(|a| a.id == LAB)
        .unwrap();
    assert_eq!(
        lab.addresses,
        [Ipv4Interface {
            address: LAB_ADDRESS,
            prefix: 24
        }]
    );
}

#[tokio::test]
async fn an_adapter_on_dhcp_gets_windows_own_address_while_sharing() {
    let host = host();
    let service = new_service(host.clone());

    let on = sharing(&service, share(LAB, WIFI)).await.unwrap();

    assert_eq!(on.address, Some(SHARED_ADDRESS));
}

#[tokio::test]
async fn a_fixed_address_windows_cannot_share_on_gets_windows_own_address() {
    let host = host();
    let mut wide = adapter(LAB, "Ethernet 2", Ipv4Addr::new(172, 16, 0, 255), false);
    wide.addresses[0].prefix = 16;
    host.set_adapters(vec![
        adapter(WIFI, "Wi-Fi", Ipv4Addr::new(10, 0, 0, 42), true),
        wide,
    ]);
    let service = new_service(host.clone());

    let on = sharing(&service, share(WIFI, LAB)).await.unwrap();

    assert_eq!(on.address, Some(SHARED_ADDRESS));
}

#[tokio::test]
async fn the_shared_adapter_gets_its_own_address_back_afterwards() {
    let host = host();
    let service = new_service(host.clone());
    sharing(&service, share(WIFI, LAB)).await.unwrap();

    sharing(&service, Request::SharingStop).await.unwrap();

    let lab = host
        .adapters_now()
        .into_iter()
        .find(|a| a.id == LAB)
        .unwrap();
    assert!(!lab.dhcp);
    assert_eq!(lab.addresses[0].address, LAB_ADDRESS);
    assert_eq!(lab.dns, [Ipv4Addr::new(1, 1, 1, 1)]);
}

#[tokio::test]
async fn the_dhcp_server_on_the_shared_adapter_pauses_and_resumes_with_the_same_settings() {
    let host = host();
    let service = new_service(host.clone());
    dhcp(&service, Request::DhcpSaveSettings(dhcp_settings())).await;
    assert!(dhcp(&service, Request::DhcpStart).await.running);

    let on = sharing(&service, share(WIFI, LAB)).await.unwrap();

    assert!(on.dhcp_paused);
    assert!(!dhcp(&service, Request::DhcpState).await.running);
    let refused = service.handle(Request::DhcpStart).await.unwrap_err();
    assert_eq!(refused.code, "paused_for_sharing");

    let off = sharing(&service, Request::SharingStop).await.unwrap();

    assert!(!off.dhcp_paused);
    let resumed = dhcp(&service, Request::DhcpState).await;
    assert!(resumed.running);
    assert_eq!(resumed.settings, Some(dhcp_settings()));
    assert_eq!(resumed.address, Some(LAB_ADDRESS));
}

#[tokio::test]
async fn a_dhcp_server_on_another_adapter_keeps_running() {
    let host = host();
    let service = new_service(host.clone());
    dhcp(&service, Request::DhcpSaveSettings(dhcp_settings())).await;
    dhcp(&service, Request::DhcpStart).await;
    host.set_adapters(vec![
        adapter(WIFI, "Wi-Fi", Ipv4Addr::new(10, 0, 0, 42), true),
        adapter(LAB, "Ethernet 2", LAB_ADDRESS, false),
        adapter("{3}", "Ethernet 3", Ipv4Addr::new(10, 9, 0, 1), false),
    ]);

    let on = sharing(&service, share(WIFI, "{3}")).await.unwrap();

    assert!(!on.dhcp_paused);
    assert!(dhcp(&service, Request::DhcpState).await.running);
}

#[tokio::test]
async fn the_status_counts_devices_on_the_shared_adapter() {
    let host = host();
    let service = new_service(host.clone());
    sharing(&service, share(WIFI, LAB)).await.unwrap();
    host.set_ipv4_neighbors(
        LAB,
        &[
            Ipv4Addr::new(192, 168, 137, 12),
            Ipv4Addr::new(192, 168, 137, 40),
            Ipv4Addr::new(192, 168, 137, 77),
        ],
    );

    let state = sharing(&service, Request::SharingState).await.unwrap();

    assert_eq!(state.devices, 3);
}

#[tokio::test]
async fn sharing_turned_on_in_windows_is_shown() {
    let host = host();
    host.set_sharing(SharingStatus {
        from: Some(WIFI.to_ascii_lowercase()),
        to: Some(LAB.to_ascii_lowercase()),
    });
    let service = new_service(host);

    let state = sharing(&service, Request::SharingState).await.unwrap();

    assert!(state.on);
    assert_eq!(state.to.as_deref(), Some(LAB));
}

#[tokio::test]
async fn when_sharing_fails_the_dhcp_server_keeps_serving() {
    let host = host();
    let service = new_service(host.clone());
    dhcp(&service, Request::DhcpSaveSettings(dhcp_settings())).await;
    dhcp(&service, Request::DhcpStart).await;
    host.set_failing("share");

    let error = sharing(&service, share(WIFI, LAB)).await.unwrap_err();

    assert_eq!(error.code, "not_allowed");
    assert!(dhcp(&service, Request::DhcpState).await.running);
    assert!(
        !sharing(&service, Request::SharingState)
            .await
            .unwrap()
            .dhcp_paused
    );
}

#[tokio::test]
async fn what_cannot_be_shared_is_refused() {
    let service = new_service(host());

    for (request, code) in [
        (share(LAB, LAB), "same_adapter"),
        (share(WIFI, "{9}"), "adapter_not_found"),
    ] {
        assert_eq!(sharing(&service, request).await.unwrap_err().code, code);
    }
}

#[tokio::test]
async fn uninstalling_ends_sharing_and_gives_the_adapter_its_settings_back() {
    let host = host();
    let service = new_service(host.clone());
    sharing(&service, share(WIFI, LAB)).await.unwrap();
    drop(service); // The uninstaller stops the service first.

    matools_service::uninstall::end_sharing(host.as_ref()).expect("sharing ended");

    assert_eq!(host.sharing_status().unwrap(), SharingStatus::default());
    let lab = host
        .adapters_now()
        .into_iter()
        .find(|a| a.id == LAB)
        .unwrap();
    assert!(!lab.dhcp);
    assert_eq!(lab.addresses[0].address, LAB_ADDRESS);
    assert_eq!(lab.dns, [Ipv4Addr::new(1, 1, 1, 1)]);
}

#[tokio::test]
async fn uninstalling_leaves_sharing_that_matools_did_not_turn_on() {
    let host = host();
    let windows_own = SharingStatus {
        from: Some(WIFI.to_ascii_lowercase()),
        to: Some(LAB.to_ascii_lowercase()),
    };
    host.set_sharing(windows_own.clone());

    matools_service::uninstall::end_sharing(host.as_ref()).expect("nothing to end");

    assert_eq!(host.sharing_status().unwrap(), windows_own);
    assert!(host.recorded_ipv4_changes().is_empty());
}

#[tokio::test]
async fn the_dhcp_server_resumes_once_windows_has_brought_the_address_back() {
    let host = host();
    let service = new_service(host.clone());
    dhcp(&service, Request::DhcpSaveSettings(dhcp_settings())).await;
    assert!(dhcp(&service, Request::DhcpStart).await.running);
    sharing(&service, share(WIFI, LAB)).await.unwrap();
    // Windows checks the address given back is not a duplicate before it
    // can be used: the first tries to open the DHCP port fail.
    host.set_address_not_ready(LAB_ADDRESS, 2);

    sharing(&service, Request::SharingStop).await.unwrap();

    let resumed = dhcp(&service, Request::DhcpState).await;
    assert!(resumed.running);
    assert_eq!(resumed.address, Some(LAB_ADDRESS));
}
