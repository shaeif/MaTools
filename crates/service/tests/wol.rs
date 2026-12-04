//! Seam 1: Wake-on-LAN through the service request interface, against the
//! fake host's sockets and storage.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use matools_host::fake::FakeHost;
use matools_protocol::wol::{RemoveDevice, SaveDevice, Wake, WolDevice, WolState};
use matools_protocol::{ErrorReply, Event, Reply, Request};
use matools_service::Service;

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

async fn wol(service: &Service, request: Request) -> Result<WolState, ErrorReply> {
    match service.handle(request).await? {
        Reply::WolState(state) => Ok(state),
        other => panic!("expected the Wake-on-LAN state, got {other:?}"),
    }
}

fn nas() -> SaveDevice {
    SaveDevice {
        id: None,
        name: "nas.lab".into(),
        mac: "00:11:32:9a:bc:de".into(),
        address: ip("192.168.50.255"),
        port: 9,
    }
}

fn wake(mac: &str, address: &str, port: u16) -> Request {
    Request::WolWake(Wake {
        mac: mac.into(),
        address: ip(address),
        port,
    })
}

#[tokio::test]
async fn wake_sends_a_magic_packet_to_the_chosen_address_and_port() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());

    wol(&service, wake("00-11-32-9A-BC-DE", "192.168.50.255", 7))
        .await
        .unwrap();

    let sent = host.recorded_udp_sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, SocketAddr::new(ip("192.168.50.255"), 7));
    let mut expected = vec![0xFF; 6];
    for _ in 0..16 {
        expected.extend([0x00, 0x11, 0x32, 0x9A, 0xBC, 0xDE]);
    }
    assert_eq!(sent[0].data, expected);
}

#[tokio::test]
async fn saved_devices_are_kept_for_everyone_on_the_pc() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());
    let mut events = service.subscribe();

    let state = wol(&service, Request::WolSave(nas())).await.unwrap();

    let device = WolDevice {
        id: 1,
        name: "nas.lab".into(),
        mac: "00-11-32-9A-BC-DE".into(),
        address: ip("192.168.50.255"),
        port: 9,
        last_woken_at: None,
    };
    assert_eq!(state.devices, std::slice::from_ref(&device));
    assert!(matches!(events.recv().await.unwrap(), Event::WolChanged(s) if s == state));
    // A service started later (another user's session, or after a restart)
    // reads the same list from the service's data folder.
    let later = FakeHost::new();
    later.set_document("wol", &host.document("wol").unwrap());
    let restarted = Service::new(Arc::new(later));
    assert_eq!(
        wol(&restarted, Request::WolState).await.unwrap().devices,
        [device]
    );
}

#[tokio::test]
async fn a_saved_device_can_be_changed_and_removed() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());
    wol(&service, Request::WolSave(nas())).await.unwrap();
    let pc = wol(
        &service,
        Request::WolSave(SaveDevice {
            name: "Office PC".into(),
            mac: "3C7C3F112233".into(),
            ..nas()
        }),
    )
    .await
    .unwrap()
    .devices[1]
        .clone();

    let changed = wol(
        &service,
        Request::WolSave(SaveDevice {
            id: Some(pc.id),
            name: "DESKTOP-7QK2".into(),
            mac: pc.mac.clone(),
            address: ip("10.0.0.255"),
            port: 7,
        }),
    )
    .await
    .unwrap();
    let removed = wol(&service, Request::WolRemove(RemoveDevice { id: 1 }))
        .await
        .unwrap();

    assert_eq!(changed.devices[1].name, "DESKTOP-7QK2");
    assert_eq!(changed.devices[1].mac, "3C-7C-3F-11-22-33");
    assert_eq!(changed.devices[1].port, 7);
    assert_eq!(
        removed.devices.iter().map(|d| d.id).collect::<Vec<_>>(),
        [pc.id]
    );
    assert!(!host.document("wol").unwrap().contains("nas.lab"));
}

#[tokio::test]
async fn waking_a_saved_device_records_when() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());
    wol(&service, Request::WolSave(nas())).await.unwrap();

    let state = wol(&service, wake("0011.329a.bcde", "192.168.50.255", 9))
        .await
        .unwrap();

    assert!(state.devices[0].last_woken_at.is_some());
}

#[tokio::test]
async fn what_cannot_be_sent_or_saved_is_refused() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());

    for (request, code) in [
        (wake("00-11-32-9A-BC", "192.168.50.255", 9), "invalid_mac"),
        (wake("00-11-32-9A-BC-DE", "ff02::1", 9), "invalid_address"),
        (
            wake("00-11-32-9A-BC-DE", "192.168.50.255", 0),
            "invalid_port",
        ),
        (
            Request::WolSave(SaveDevice {
                name: "  ".into(),
                ..nas()
            }),
            "invalid_name",
        ),
        (
            Request::WolSave(SaveDevice {
                id: Some(42),
                ..nas()
            }),
            "unknown_device",
        ),
    ] {
        assert_eq!(wol(&service, request).await.unwrap_err().code, code);
    }
    assert!(host.recorded_udp_sent().is_empty());
}
