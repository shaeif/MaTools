//! Seam 1: IP Config through the service request interface, against the fake
//! host.

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use matools_host::adapters::{Adapter as HostAdapter, Ipv4Interface as HostInterface, LinkStatus};
use matools_host::fake::FakeHost;
use matools_protocol::ip_config::{Adapter, AdaptersReply, Ipv4Interface};
use matools_protocol::{Event, Reply, Request};
use matools_service::Service;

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

    let event = events.try_recv().expect("an adapters event");
    let Event::IpConfigAdaptersChanged(AdaptersReply { adapters }) = event else {
        panic!("expected adapters changed, got {event:?}");
    };
    assert!(!adapters[0].connected);
    assert!(events.try_recv().is_err(), "one event per change");
}

#[tokio::test(start_paused = true)]
async fn says_nothing_while_the_adapters_stay_the_same() {
    let (_host, service) = service_with(vec![ethernet()]);
    service.start_watching();
    let mut events = service.subscribe();

    tokio::time::sleep(Duration::from_secs(30)).await;

    assert!(events.try_recv().is_err());
}
