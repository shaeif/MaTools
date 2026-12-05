//! Seam 1: IP Config through the service request interface, against the fake
//! host.

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use matools_host::adapters::{
    Adapter as HostAdapter, AddressSettings as HostAddress, DnsSettings,
    Ipv4Interface as HostInterface, Ipv4Settings, LinkStatus,
};
use matools_host::fake::FakeHost;
use matools_protocol::ip_config::{
    Adapter, AdapterRequest, AdaptersReply, AddressCheck, AddressSettings, ApplyRequest,
    CheckAddressReply, CheckAddressRequest, Ipv4Interface,
};
use matools_protocol::{Event, Reply, Request};
use matools_service::Service;
use tokio::sync::broadcast;

fn ethernet() -> HostAdapter {
    HostAdapter {
        id: "{11111111-1111-1111-1111-111111111111}".into(),
        name: "Ethernet".into(),
        description: "Intel(R) Ethernet Connection I219-V".into(),
        status: LinkStatus::Up,
        speed_bps: Some(1_000_000_000),
        mac: Some("8C-16-45-12-34-56".into()),
        dhcp: true,
        addresses: vec![HostInterface {
            address: Ipv4Addr::new(192, 168, 1, 23),
            prefix: 24,
        }],
        gateway: Some(Ipv4Addr::new(192, 168, 1, 1)),
        dns: vec![Ipv4Addr::new(192, 168, 1, 1)],
        dns_automatic: true,
    }
}

fn usb_ethernet() -> HostAdapter {
    HostAdapter {
        id: "{22222222-2222-2222-2222-222222222222}".into(),
        name: "Ethernet 2".into(),
        description: "USB 2.5GbE".into(),
        status: LinkStatus::Down,
        speed_bps: None,
        mac: Some("00-E0-4C-68-00-01".into()),
        dhcp: false,
        addresses: vec![HostInterface {
            address: Ipv4Addr::new(172, 16, 5, 10),
            prefix: 16,
        }],
        gateway: Some(Ipv4Addr::new(172, 16, 0, 1)),
        dns: vec![Ipv4Addr::new(1, 1, 1, 1), Ipv4Addr::new(8, 8, 8, 8)],
        dns_automatic: false,
    }
}

fn service_with(adapters: Vec<HostAdapter>) -> (Arc<FakeHost>, Arc<Service>) {
    let host = Arc::new(FakeHost::new());
    host.set_adapters(adapters);
    let service = Service::new(host.clone());
    (host, service)
}

#[tokio::test]
async fn lists_the_adapters_with_their_address_settings() {
    let (_host, service) = service_with(vec![ethernet(), usb_ethernet()]);

    let reply = service.handle(Request::IpConfigAdapters).await;

    let Ok(Reply::IpConfigAdapters(AdaptersReply { adapters })) = reply else {
        panic!("expected the adapters, got {reply:?}");
    };
    assert_eq!(
        adapters[0],
        Adapter {
            id: "{11111111-1111-1111-1111-111111111111}".into(),
            name: "Ethernet".into(),
            description: "Intel(R) Ethernet Connection I219-V".into(),
            connected: true,
            speed_bps: Some(1_000_000_000),
            mac: Some("8C-16-45-12-34-56".into()),
            dhcp: true,
            addresses: vec![Ipv4Interface {
                address: Ipv4Addr::new(192, 168, 1, 23),
                prefix: 24
            }],
            gateway: Some(Ipv4Addr::new(192, 168, 1, 1)),
            dns: vec![Ipv4Addr::new(192, 168, 1, 1)],
            dns_automatic: true,
        }
    );
    assert_eq!(adapters[1].name, "Ethernet 2");
    assert!(!adapters[1].connected);
    assert!(!adapters[1].dhcp);
    assert_eq!(adapters[1].dns.len(), 2);
}

#[tokio::test(start_paused = true)]
async fn tells_the_apps_when_a_cable_is_unplugged() {
    let (host, service) = service_with(vec![ethernet(), usb_ethernet()]);
    service.start_watching();
    let mut events = service.subscribe();

    host.change_adapter("{11111111-1111-1111-1111-111111111111}", |a| {
        a.status = LinkStatus::Down;
        a.speed_bps = None;
    });
    tokio::time::sleep(Duration::from_secs(5)).await;

    let changes = adapter_changes(&mut events);
    assert_eq!(changes.len(), 1, "one event per change");
    assert!(!changes[0][0].connected);
}

#[tokio::test(start_paused = true)]
async fn says_nothing_while_the_adapters_stay_the_same() {
    let (_host, service) = service_with(vec![ethernet()]);
    service.start_watching();
    let mut events = service.subscribe();

    tokio::time::sleep(Duration::from_secs(30)).await;

    assert!(adapter_changes(&mut events).is_empty());
}

/// The adapter lists announced so far; other events (e.g. the traffic
/// samples sent every second) are skipped.
fn adapter_changes(events: &mut broadcast::Receiver<Event>) -> Vec<Vec<Adapter>> {
    let mut changes = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let Event::IpConfigAdaptersChanged(AdaptersReply { adapters }) = event {
            changes.push(adapters);
        }
    }
    changes
}

const ETHERNET: &str = "{11111111-1111-1111-1111-111111111111}";
const USB: &str = "{22222222-2222-2222-2222-222222222222}";

fn fixed(address: [u8; 4], prefix: u8, gateway: Option<[u8; 4]>) -> AddressSettings {
    AddressSettings::Static {
        address: Ipv4Addr::from(address),
        prefix,
        gateway: gateway.map(Ipv4Addr::from),
    }
}

fn apply(adapter_id: &str, address: AddressSettings, dns: Option<Vec<Ipv4Addr>>) -> Request {
    Request::IpConfigApply(ApplyRequest {
        adapter_id: adapter_id.into(),
        address,
        dns,
    })
}

#[tokio::test]
async fn sets_a_fixed_address_with_mask_gateway_and_dns() {
    let (host, service) = service_with(vec![ethernet(), usb_ethernet()]);

    let reply = service
        .handle(apply(
            ETHERNET,
            fixed([192, 168, 10, 50], 24, Some([192, 168, 10, 1])),
            Some(vec![
                Ipv4Addr::new(192, 168, 10, 2),
                Ipv4Addr::new(1, 1, 1, 1),
            ]),
        ))
        .await;

    assert_eq!(
        host.recorded_ipv4_changes(),
        vec![(
            ETHERNET.to_string(),
            Ipv4Settings {
                address: HostAddress::Static {
                    address: HostInterface {
                        address: Ipv4Addr::new(192, 168, 10, 50),
                        prefix: 24
                    },
                    gateway: Some(Ipv4Addr::new(192, 168, 10, 1)),
                },
                dns: DnsSettings::Manual(vec![
                    Ipv4Addr::new(192, 168, 10, 2),
                    Ipv4Addr::new(1, 1, 1, 1)
                ]),
            }
        )]
    );
    let Ok(Reply::IpConfigApplied(AdaptersReply { adapters })) = reply else {
        panic!("expected the adapters, got {reply:?}");
    };
    assert!(!adapters[0].dhcp);
    assert_eq!(
        adapters[0].addresses[0].address,
        Ipv4Addr::new(192, 168, 10, 50)
    );
}

#[tokio::test]
async fn switches_to_dhcp_with_automatic_or_typed_in_dns() {
    let (host, service) = service_with(vec![ethernet(), usb_ethernet()]);

    service
        .handle(apply(USB, AddressSettings::Dhcp, None))
        .await
        .expect("dhcp with automatic dns");
    service
        .handle(apply(
            USB,
            AddressSettings::Dhcp,
            Some(vec![Ipv4Addr::new(9, 9, 9, 9)]),
        ))
        .await
        .expect("dhcp with typed-in dns");

    let changes = host.recorded_ipv4_changes();
    assert_eq!(
        changes[0].1,
        Ipv4Settings {
            address: HostAddress::Dhcp,
            dns: DnsSettings::Automatic
        }
    );
    assert_eq!(
        changes[1].1,
        Ipv4Settings {
            address: HostAddress::Dhcp,
            dns: DnsSettings::Manual(vec![Ipv4Addr::new(9, 9, 9, 9)])
        }
    );
}

#[tokio::test]
async fn refuses_settings_that_cannot_work_and_changes_nothing() {
    let (host, service) = service_with(vec![ethernet()]);

    let outside = service
        .handle(apply(
            ETHERNET,
            fixed([192, 168, 1, 5], 24, Some([192, 168, 2, 1])),
            Some(vec![]),
        ))
        .await;
    let broadcast = service
        .handle(apply(
            ETHERNET,
            fixed([192, 168, 1, 255], 24, None),
            Some(vec![]),
        ))
        .await;
    let no_dns_choice = service
        .handle(apply(ETHERNET, fixed([192, 168, 1, 5], 24, None), None))
        .await;

    for reply in [outside, broadcast, no_dns_choice] {
        let Err(error) = reply else {
            panic!("expected a refusal, got {reply:?}");
        };
        assert_eq!(error.code, "invalid_settings");
    }
    assert!(host.recorded_ipv4_changes().is_empty());
}

#[tokio::test]
async fn says_when_the_adapter_is_gone() {
    let (_host, service) = service_with(vec![ethernet()]);

    let reply = service
        .handle(apply("{gone}", AddressSettings::Dhcp, None))
        .await;

    assert_eq!(reply.unwrap_err().code, "adapter_not_found");
}

#[tokio::test]
async fn other_widgets_hear_about_the_change_at_once() {
    let (_host, service) = service_with(vec![ethernet()]);
    let mut events = service.subscribe();

    service
        .handle(apply(
            ETHERNET,
            fixed([192, 168, 1, 77], 24, None),
            Some(vec![]),
        ))
        .await
        .expect("applied");

    let Ok(Event::IpConfigAdaptersChanged(AdaptersReply { adapters })) = events.try_recv() else {
        panic!("expected adapters changed");
    };
    assert_eq!(
        adapters[0].addresses[0].address,
        Ipv4Addr::new(192, 168, 1, 77)
    );
}

#[tokio::test(start_paused = true)]
async fn an_applied_change_is_announced_once() {
    let (_host, service) = service_with(vec![ethernet()]);
    service.start_watching();
    let mut events = service.subscribe();

    service
        .handle(apply(
            ETHERNET,
            fixed([192, 168, 1, 77], 24, None),
            Some(vec![]),
        ))
        .await
        .expect("applied");
    tokio::time::sleep(Duration::from_secs(10)).await;

    assert_eq!(
        adapter_changes(&mut events).len(),
        1,
        "the watcher must not repeat it"
    );
}

#[tokio::test]
async fn renews_the_lease_of_a_dhcp_adapter() {
    let (host, service) = service_with(vec![ethernet(), usb_ethernet()]);

    let renewed = service
        .handle(Request::IpConfigRenew(AdapterRequest {
            adapter_id: ETHERNET.into(),
        }))
        .await;
    let fixed_one = service
        .handle(Request::IpConfigRenew(AdapterRequest {
            adapter_id: USB.into(),
        }))
        .await;

    assert!(
        matches!(renewed, Ok(Reply::IpConfigRenewed(_))),
        "{renewed:?}"
    );
    assert_eq!(fixed_one.unwrap_err().code, "not_dhcp");
    assert_eq!(host.recorded_renewals(), vec![ETHERNET.to_string()]);
}

#[tokio::test]
async fn renewing_an_unplugged_adapter_says_it_has_no_link() {
    let unplugged = HostAdapter {
        status: LinkStatus::Down,
        speed_bps: None,
        addresses: vec![],
        ..ethernet()
    };
    let (host, service) = service_with(vec![unplugged]);

    let renewed = service
        .handle(Request::IpConfigRenew(AdapterRequest {
            adapter_id: ETHERNET.into(),
        }))
        .await;

    assert_eq!(renewed.unwrap_err().code, "no_link");
    assert!(host.recorded_renewals().is_empty());
}

async fn check(service: &Service, address: [u8; 4]) -> AddressCheck {
    let reply = service
        .handle(Request::IpConfigCheckAddress(CheckAddressRequest {
            adapter_id: ETHERNET.into(),
            address: Ipv4Addr::from(address),
        }))
        .await;
    let Ok(Reply::IpConfigAddressChecked(CheckAddressReply { result })) = reply else {
        panic!("expected a check result, got {reply:?}");
    };
    result
}

#[tokio::test]
async fn warns_when_a_fixed_address_already_answers() {
    let (host, service) = service_with(vec![ethernet()]);
    host.set_answering(vec![Ipv4Addr::new(192, 168, 1, 40)]);

    assert_eq!(
        check(&service, [192, 168, 1, 40]).await,
        AddressCheck::InUse
    );
    assert_eq!(check(&service, [192, 168, 1, 41]).await, AddressCheck::Free);
    // The adapter's own address is not someone else's.
    host.set_answering(vec![Ipv4Addr::new(192, 168, 1, 23)]);
    assert_eq!(check(&service, [192, 168, 1, 23]).await, AddressCheck::Free);
    // Another subnet can't be asked from here.
    assert_eq!(
        check(&service, [10, 0, 0, 5]).await,
        AddressCheck::NotChecked
    );
}
