//! Seam 1: Wi-Fi through the service request interface, against the fake
//! host's radio.

use std::sync::Arc;
use std::time::Duration;

use matools_host::fake::FakeHost;
use matools_host::wifi::{WifiBss, WifiLink, WifiSecurity, WifiStatus};
use matools_protocol::wifi::{Connection, Network, PasswordReply, Security, WifiState};
use matools_protocol::{ErrorReply, Event, Reply, Request};
use matools_service::Service;

const LAB_5G: [u8; 6] = [0x02, 0, 0, 0, 0, 1];

fn bss(ssid: &str, last: u8, signal: u8, mhz: u32, security: WifiSecurity) -> WifiBss {
    WifiBss {
        ssid: ssid.into(),
        bssid: [0x02, 0, 0, 0, 0, last],
        signal,
        frequency_mhz: mhz,
        width_mhz: Some(if mhz > 5000 { 80 } else { 20 }),
        security: Some(security),
    }
}

fn connected_to_lab(signal: u8) -> WifiStatus {
    WifiStatus {
        adapter: "Intel(R) Wi-Fi 6 AX201 160MHz".into(),
        link: Some(WifiLink {
            ssid: "Lab-5G".into(),
            profile: "Lab-5G".into(),
            bssid: LAB_5G,
            signal,
            rx_kbps: 866_700,
            security: WifiSecurity::Wpa3Personal,
            generation: Some(6),
        }),
    }
}

fn lab() -> (Arc<FakeHost>, Arc<Service>) {
    let host = Arc::new(FakeHost::new());
    host.set_wifi(Some(connected_to_lab(78)));
    host.set_wifi_networks(vec![
        bss("Lab-2G", 2, 60, 2437, WifiSecurity::Wpa2Personal),
        bss("Guest", 3, 55, 2437, WifiSecurity::Open),
        bss("Lab-5G", 1, 78, 5180, WifiSecurity::Wpa3Personal),
        // Another access point of the same network on the same band.
        bss("Lab-5G", 9, 90, 5745, WifiSecurity::Wpa3Personal),
        bss("", 4, 20, 2462, WifiSecurity::Wpa2Personal),
        bss("Neighbour-5G", 5, 40, 5745, WifiSecurity::Wpa2Personal),
    ]);
    let service = Service::new(host.clone());
    (host, service)
}

async fn wifi(service: &Service, request: Request) -> Result<WifiState, ErrorReply> {
    match service.handle(request).await? {
        Reply::WifiState(state) => Ok(state),
        other => panic!("expected the Wi-Fi state, got {other:?}"),
    }
}

async fn password(service: &Service) -> Result<PasswordReply, ErrorReply> {
    match service.handle(Request::WifiPassword).await? {
        Reply::WifiPassword(reply) => Ok(reply),
        other => panic!("expected the password, got {other:?}"),
    }
}

fn network(ssid: &str, signal: u8, mhz: u32, channel: u16, security: Security) -> Network {
    Network {
        ssid: ssid.into(),
        signal,
        frequency_mhz: mhz,
        channel,
        security: Some(security),
        connected: false,
    }
}

#[tokio::test]
async fn shows_the_connection_and_the_networks_around() {
    let (_host, service) = lab();

    let state = wifi(&service, Request::WifiState).await.unwrap();

    assert_eq!(
        state.adapter.as_deref(),
        Some("Intel(R) Wi-Fi 6 AX201 160MHz")
    );
    assert_eq!(
        state.connection,
        Some(Connection {
            ssid: "Lab-5G".into(),
            signal: 78,
            frequency_mhz: Some(5180),
            channel: Some(36),
            width_mhz: Some(80),
            link_mbps: 866,
            security: Security::Wpa3Personal,
            generation: Some(6),
        })
    );
    assert_eq!(
        state.networks,
        [
            Network {
                connected: true,
                ..network("Lab-5G", 78, 5180, 36, Security::Wpa3Personal)
            },
            network("Lab-2G", 60, 2437, 6, Security::Wpa2Personal),
            network("Guest", 55, 2437, 6, Security::Open),
            network("Neighbour-5G", 40, 5745, 149, Security::Wpa2Personal),
            network("", 20, 2462, 11, Security::Wpa2Personal),
        ],
        "connected first, then strongest; one row per network and band"
    );
}

#[tokio::test]
async fn a_pc_without_wifi_says_so() {
    let service = Service::new(Arc::new(FakeHost::new()));

    let state = wifi(&service, Request::WifiState).await.unwrap();

    assert_eq!(state.adapter, None);
    assert_eq!(state.connection, None);
    assert!(state.networks.is_empty());
    assert_eq!(password(&service).await.unwrap_err().code, "no_wifi");
}

#[tokio::test(start_paused = true)]
async fn a_rescan_lists_what_the_adapter_hears_afterwards() {
    let (host, service) = lab();
    host.set_wifi_networks_after_scan(vec![bss("Lab-5G", 1, 80, 5180, WifiSecurity::Wpa3Personal)]);

    let state = wifi(&service, Request::WifiScan).await.unwrap();

    assert_eq!(host.wifi_scans(), 1);
    assert_eq!(state.networks.len(), 1);
}

#[tokio::test]
async fn shows_the_saved_password_of_the_connected_network() {
    let (host, service) = lab();
    host.set_wifi_key("Lab-5G", Some("tea & biscuits"));

    assert_eq!(
        password(&service).await.unwrap(),
        PasswordReply {
            ssid: "Lab-5G".into(),
            password: Some("tea & biscuits".into()),
        }
    );
}

#[tokio::test]
async fn a_password_that_cannot_be_shown_says_why() {
    let (host, service) = lab();
    assert_eq!(
        password(&service).await.unwrap_err().code,
        "no_saved_password"
    );

    host.set_wifi_key("Lab-5G", None);
    assert_eq!(
        password(&service).await.unwrap().password,
        None,
        "open network"
    );

    // Windows refuses to reveal the key (it does to non-administrators).
    host.set_failing("wifi_key");
    assert_eq!(
        password(&service).await.unwrap_err().code,
        "password_hidden"
    );

    host.set_wifi(Some(WifiStatus {
        link: None,
        ..connected_to_lab(0)
    }));
    assert_eq!(password(&service).await.unwrap_err().code, "not_connected");
}

#[tokio::test]
async fn disconnecting_leaves_the_network() {
    let (_host, service) = lab();
    wifi(&service, Request::WifiState).await.unwrap();
    let mut events = service.subscribe();

    let state = wifi(&service, Request::WifiDisconnect).await.unwrap();

    assert_eq!(state.connection, None);
    assert!(state.networks.iter().all(|n| !n.connected));
    assert!(matches!(events.try_recv(), Ok(Event::WifiChanged(s)) if s.connection.is_none()));
}

#[tokio::test(start_paused = true)]
async fn the_apps_hear_when_the_signal_changes() {
    let (host, service) = lab();
    service.start_watching();
    wifi(&service, Request::WifiState).await.unwrap();
    let mut events = service.subscribe();

    host.set_wifi(Some(connected_to_lab(41)));
    tokio::time::sleep(Duration::from_secs(12)).await;

    let changes: Vec<WifiState> = std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|event| match event {
            Event::WifiChanged(state) => Some(state),
            _ => None,
        })
        .collect();
    assert_eq!(changes.len(), 1, "once per change");
    assert_eq!(changes[0].connection.as_ref().unwrap().signal, 41);
}

#[tokio::test]
async fn windows_keeping_the_location_to_itself_is_told_apart() {
    for refused in ["wifi_status", "wifi_networks"] {
        let (host, service) = lab();
        host.set_failing(refused);
        assert_eq!(
            wifi(&service, Request::WifiState).await.unwrap_err().code,
            "location_denied"
        );
    }
    let (host, service) = lab();
    host.set_failing("wifi_scan");
    assert_eq!(
        wifi(&service, Request::WifiScan).await.unwrap_err().code,
        "location_denied"
    );
}

/// Windows asks for the location at the first look, so MaTools must not
/// look before someone opens the Wi-Fi tool.
#[tokio::test(start_paused = true)]
async fn the_wifi_is_not_read_until_someone_looks() {
    let (host, service) = lab();
    service.start_watching();
    tokio::time::sleep(Duration::from_secs(30)).await;
    assert_eq!(host.recorded_wifi_reads(), 0);

    wifi(&service, Request::WifiState).await.unwrap();
    tokio::time::sleep(Duration::from_secs(30)).await;
    assert!(host.recorded_wifi_reads() > 1);
}
