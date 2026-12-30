//! Seam 1: Packet Capture through the service request interface, with
//! packets passing the fake host's interfaces.

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use matools_host::adapters::{Adapter as HostAdapter, Ipv4Interface, LinkStatus};
use matools_host::fake::FakeHost;
use matools_host::frames::{CaptureDevice, CapturedPacket};
use matools_host::{Rights, User};
use matools_protocol::capture::{
    CaptureSettings, CaptureState, Ended, FollowRequest, Note, OpenRequest, PacketRequest,
    PacketsReply, PacketsRequest, SaveRequest, StatisticsRequest, Stream,
};
use matools_protocol::service::Server;
use matools_protocol::{ErrorReply, Event, Reply, Request};
use matools_service::{Caller, Service};

const LAB: &str = "{22222222-2222-2222-2222-222222222222}";
const FOLDER: &str = r"C:\Logs\Captures";
/// The fake's clock at the start: 2026-01-01T00:00:00Z.
const FILE: &str = "capture-2026-01-01-000000.pcap";

fn device(id: &str, description: &str, loopback: bool, connected: bool) -> CaptureDevice {
    CaptureDevice {
        id: id.into(),
        description: description.into(),
        loopback,
        connected,
    }
}

fn host() -> Arc<FakeHost> {
    let host = Arc::new(FakeHost::new());
    host.set_adapters(vec![HostAdapter {
        id: LAB.into(),
        name: "Ethernet".into(),
        description: "Intel(R) Ethernet Connection I219-V".into(),
        status: LinkStatus::Up,
        speed_bps: Some(1_000_000_000),
        mac: Some("3C-7C-3F-11-22-33".into()),
        dhcp: true,
        addresses: vec![Ipv4Interface {
            address: Ipv4Addr::new(192, 168, 50, 23),
            prefix: 24,
        }],
        gateway: None,
        dns: vec![],
        dns_automatic: true,
    }]);
    host.set_capture_devices(vec![
        device("{33333333}", "WAN Miniport (IP)", false, true),
        device(
            "Loopback",
            "Adapter for loopback traffic capture",
            true,
            false,
        ),
        device(LAB, "Intel(R) Ethernet Connection I219-V", false, true),
    ]);
    host
}

fn settings() -> CaptureSettings {
    CaptureSettings {
        interface_id: Some(LAB.into()),
        ..CaptureSettings::default()
    }
}

async fn capture(service: &Service, request: Request) -> Result<CaptureState, ErrorReply> {
    match service.handle(request).await? {
        Reply::CaptureState(state) => Ok(state),
        other => panic!("expected the capture state, got {other:?}"),
    }
}

async fn start(service: &Service, settings: CaptureSettings) -> Result<CaptureState, ErrorReply> {
    capture(service, Request::CaptureStart(settings)).await
}

fn all(after: u64) -> PacketsRequest {
    PacketsRequest {
        after,
        before: None,
        filter: String::new(),
    }
}

async fn packets(service: &Service, after: u64) -> PacketsReply {
    shown(service, all(after)).await
}

async fn shown(service: &Service, request: PacketsRequest) -> PacketsReply {
    match service.handle(Request::CapturePackets(request)).await {
        Ok(Reply::CapturePackets(reply)) => reply,
        other => panic!("expected packets, got {other:?}"),
    }
}

/// An ARP request for 192.168.50.1, kept whole.
fn arp() -> CapturedPacket {
    let mut data = vec![0xFF; 6];
    data.extend([0x3C, 0x7C, 0x3F, 0x11, 0x22, 0x33, 8, 6]);
    data.extend([0, 1, 8, 0, 6, 4, 0, 1]);
    data.extend([0x3C, 0x7C, 0x3F, 0x11, 0x22, 0x33, 192, 168, 50, 23]);
    data.extend([0, 0, 0, 0, 0, 0, 192, 168, 50, 1]);
    CapturedPacket {
        time_us: 1_767_225_600_000_000,
        length: 42,
        data,
    }
}

/// The state once `done` says so, from the events.
async fn until(
    events: &mut tokio::sync::broadcast::Receiver<Event>,
    done: impl Fn(&CaptureState) -> bool,
) -> CaptureState {
    let waiting = async {
        loop {
            if let Event::CaptureChanged(state) = events.recv().await.unwrap()
                && done(&state)
            {
                return state;
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(10), waiting)
        .await
        .expect("the capture got there")
}

#[tokio::test]
async fn lists_connected_adapters_first_by_their_windows_names() {
    let service = Service::new(host());
    let Ok(Reply::CaptureInterfaces(reply)) = service.handle(Request::CaptureInterfaces).await
    else {
        panic!("expected the interfaces");
    };
    let listed: Vec<_> = reply
        .interfaces
        .iter()
        .map(|i| (i.name.as_deref(), i.address.as_deref(), i.connected))
        .collect();
    assert_eq!(
        listed,
        [
            (Some("Ethernet"), Some("192.168.50.23"), true),
            (None, None, true),
            (None, None, true),
        ]
    );
    assert!(reply.interfaces[1].loopback);
}

#[tokio::test]
async fn captures_with_the_chosen_configuration_to_a_file_and_the_list() {
    let host = host();
    let service = Service::new(host.clone());
    let mut events = service.subscribe();

    let started = start(
        &service,
        CaptureSettings {
            filter: " arp or port 53 ".into(),
            promiscuous: false,
            snapshot: Some(128),
            ..settings()
        },
    )
    .await
    .unwrap();

    assert!(started.running);
    let (on, options) = host.packet_capture().unwrap();
    assert_eq!(on, LAB);
    assert_eq!(options.filter, "arp or port 53");
    assert!(!options.promiscuous);
    assert_eq!(options.snapshot, 128);

    host.pass_packets(vec![arp(), arp()]);
    let now = until(&mut events, |s| s.packets == 2).await;
    assert_eq!(now.bytes, 84);

    let list = packets(&service, 1).await;
    assert_eq!(list.run, 1);
    assert_eq!(list.packets.len(), 1);
    assert_eq!(list.packets[0].id, 2);
    assert_eq!(list.packets[0].protocol, "ARP");
    assert_eq!(
        list.packets[0].info,
        "who has 192.168.50.1? tell 192.168.50.23"
    );
    let Ok(Reply::CapturePacket(whole)) = service
        .handle(Request::CapturePacket(PacketRequest { id: 2 }))
        .await
    else {
        panic!("expected a packet");
    };
    assert_eq!(whole.layers.len(), 2);
    assert!(whole.data.starts_with("ffffffffffff3c7c3f112233"));

    let ended = capture(&service, Request::CaptureStop).await.unwrap();
    assert_eq!(ended.ended, Some(Ended::Stopped));
    assert!(!ended.running);
    let size = 24 + 2 * (16 + 42);
    let file = ended.file.unwrap();
    assert_eq!((file.name.as_str(), file.size), (FILE, size));
    let written = host.file(FOLDER, FILE).unwrap();
    assert_eq!(written.len() as u64, size);
    assert_eq!(written[0..4], [0xD4, 0xC3, 0xB2, 0xA1]);
    assert!(host.packet_capture().is_none());
}

#[tokio::test]
async fn stopping_keeps_the_packets_that_just_came_in() {
    let host = host();
    let service = Service::new(host.clone());
    start(&service, settings()).await.unwrap();

    host.pass_packets(vec![arp(); 3]);
    let ended = capture(&service, Request::CaptureStop).await.unwrap();

    assert_eq!(ended.packets, 3);
    assert_eq!(ended.file.unwrap().size, 24 + 3 * 58);
}

#[tokio::test]
async fn stops_by_itself_at_the_packet_limit() {
    let host = host();
    let service = Service::new(host.clone());
    let mut events = service.subscribe();
    start(
        &service,
        CaptureSettings {
            stop_packets: Some(2),
            ..settings()
        },
    )
    .await
    .unwrap();

    host.pass_packets(vec![arp(); 5]);

    let ended = until(&mut events, |s| !s.running).await;
    assert_eq!(ended.ended, Some(Ended::PacketLimit));
    assert_eq!(ended.packets, 2);
    assert_eq!(host.file(FOLDER, FILE).unwrap().len(), 24 + 2 * 58);
}

#[tokio::test]
async fn stops_by_itself_before_the_file_passes_its_size_limit() {
    let host = host();
    let service = Service::new(host.clone());
    let mut events = service.subscribe();
    start(
        &service,
        CaptureSettings {
            stop_megabytes: Some(1),
            ..settings()
        },
    )
    .await
    .unwrap();

    let big = CapturedPacket {
        length: 300_000,
        data: vec![0; 300_000],
        ..arp()
    };
    host.pass_packets(vec![big; 5]);

    let ended = until(&mut events, |s| !s.running).await;
    assert_eq!(ended.ended, Some(Ended::SizeLimit));
    assert_eq!(ended.packets, 3);
    assert!(ended.file.unwrap().size <= 1024 * 1024);
}

#[tokio::test(start_paused = true)]
async fn stops_by_itself_when_the_time_is_up() {
    let host = host();
    let service = Service::new(host.clone());
    let mut events = service.subscribe();
    start(
        &service,
        CaptureSettings {
            stop_seconds: Some(5),
            save: false,
            ..settings()
        },
    )
    .await
    .unwrap();

    let ended = until(&mut events, |s| !s.running).await;
    assert_eq!(ended.ended, Some(Ended::TimeLimit));
    assert_eq!(ended.file, None);
}

#[tokio::test]
async fn an_unplugged_interface_ends_the_capture() {
    let host = host();
    let service = Service::new(host.clone());
    let mut events = service.subscribe();
    start(&service, settings()).await.unwrap();

    host.end_captures();

    let ended = until(&mut events, |s| !s.running).await;
    assert_eq!(ended.ended, Some(Ended::InterfaceGone));
}

#[tokio::test]
async fn says_how_many_packets_were_missed() {
    let host = host();
    let service = Service::new(host.clone());
    start(&service, settings()).await.unwrap();
    host.set_dropped_packets(7);

    let ended = capture(&service, Request::CaptureStop).await.unwrap();
    assert_eq!(ended.dropped, 7);
}

#[tokio::test]
async fn a_second_capture_starts_over_in_its_own_file() {
    let host = host();
    let service = Service::new(host.clone());
    start(&service, settings()).await.unwrap();
    host.pass_packets(vec![arp()]);

    let again = start(&service, settings()).await.unwrap();

    assert_eq!((again.run, again.packets), (2, 0));
    assert!(packets(&service, 0).await.packets.is_empty());
    assert_eq!(again.file.unwrap().name, "capture-2026-01-01-000000-2.pcap");
    assert_eq!(host.file(FOLDER, FILE).unwrap().len(), 24 + 58);
}

#[tokio::test]
async fn refuses_what_cannot_work_and_says_why() {
    let host = host();
    let service = Service::new(host.clone());
    let cases = [
        (
            CaptureSettings {
                filter: "nonsense".into(),
                ..settings()
            },
            "bad_filter",
        ),
        (
            CaptureSettings {
                interface_id: Some("{gone}".into()),
                ..settings()
            },
            "interface_not_found",
        ),
        (
            CaptureSettings {
                folder: "Captures".into(),
                ..settings()
            },
            "invalid_folder",
        ),
        (
            CaptureSettings {
                snapshot: Some(0),
                ..settings()
            },
            "invalid_settings",
        ),
        (
            CaptureSettings {
                stop_packets: Some(0),
                ..settings()
            },
            "invalid_settings",
        ),
    ];
    for (settings, code) in cases {
        assert_eq!(start(&service, settings).await.unwrap_err().code, code);
    }
    host.set_folder_read_only(FOLDER);
    let refused = start(&service, settings()).await.unwrap_err();
    assert_eq!(refused.code, "save_failed");
    host.set_npcap_installed(false);
    let refused = start(&service, settings()).await.unwrap_err();
    assert_eq!(refused.code, "npcap_missing");
    assert!(
        !capture(&service, Request::CaptureState)
            .await
            .unwrap()
            .npcap
    );
    assert!(host.packet_capture().is_none());
}

#[tokio::test]
async fn an_account_that_may_not_change_the_pc_sees_no_traffic() {
    let host = host();
    let service = Service::new(host.clone());
    host.set_rights("S-1-5-21-9", Rights::ReadOnly);
    let caller = Caller::User(User::named("S-1-5-21-9"));

    for request in [
        Request::CaptureStart(settings()),
        Request::CaptureStop,
        Request::CapturePackets(all(0)),
        Request::CaptureOpen(OpenRequest {
            path: r"C:\a.pcap".into(),
        }),
        Request::CaptureSave(SaveRequest {
            filter: String::new(),
            folder: FOLDER.into(),
        }),
        Request::CaptureClear,
        Request::CaptureFollow(FollowRequest { stream: HTTP }),
        Request::CaptureStatistics(StatisticsRequest {
            filter: String::new(),
        }),
        Request::CapturePacket(PacketRequest { id: 1 }),
    ] {
        let refused = service.handle_from(&caller, request).await.unwrap_err();
        assert_eq!(refused.code, "needs_approval");
    }
    assert!(
        service
            .handle_from(&caller, Request::CaptureState)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn ends_with_the_service_and_is_not_started_again_after_an_update() {
    let host = host();
    let service = Service::new(host.clone());
    start(&service, settings()).await.unwrap();
    let Ok(Reply::RunningServers(running)) = service.handle(Request::RunningServers).await else {
        panic!("expected the servers");
    };
    assert_eq!(running.running, [Server::Capture]);
    let Ok(Reply::RunningServers(remembered)) = service.handle(Request::RememberServers).await
    else {
        panic!("expected the servers");
    };
    assert!(remembered.running.is_empty());

    service.stop_servers().await;
    assert!(host.packet_capture().is_none());

    let new = Service::new(host.clone());
    let state = capture(&new, Request::CaptureState).await.unwrap();
    assert!(!state.running);
    assert_eq!(state.settings, settings(), "the settings are remembered");
}

const HTTP: Stream = Stream {
    tcp: true,
    number: 0,
};

/// A TCP packet between 192.168.50.23:51000 and 192.168.50.1:80.
fn tcp(out: bool, sequence: u32, data: &[u8]) -> CapturedPacket {
    let mut packet = vec![0; 12];
    packet.extend([8, 0, 0x45, 0]);
    packet.extend((40 + data.len() as u16).to_be_bytes());
    packet.extend([0, 0, 0x40, 0, 64, 6, 0, 0]);
    let (pc, server) = ([192, 168, 50, 23], [192, 168, 50, 1]);
    let (from, to) = if out { (pc, server) } else { (server, pc) };
    packet.extend(from);
    packet.extend(to);
    let (from, to) = if out { (51000u16, 80u16) } else { (80, 51000) };
    packet.extend(from.to_be_bytes());
    packet.extend(to.to_be_bytes());
    packet.extend(sequence.to_be_bytes());
    packet.extend([0, 0, 0, 1, 0x50, 0x18, 4, 0, 0, 0, 0, 0]);
    packet.extend(data);
    CapturedPacket {
        length: packet.len() as u32,
        data: packet,
        ..arp()
    }
}

/// A service that has captured a web request (sent twice) with its answer,
/// and an ARP request before them.
async fn with_a_web_request() -> (Arc<FakeHost>, Arc<Service>) {
    let host = host();
    let service = Service::new(host.clone());
    start(&service, settings()).await.unwrap();
    host.pass_packets(vec![
        arp(),
        tcp(true, 100, b"GET / HTTP/1.1\r\n\r\n"),
        tcp(true, 100, b"GET / HTTP/1.1\r\n\r\n"),
        tcp(false, 500, b"HTTP/1.1 200 OK\r\n\r\nhi"),
    ]);
    capture(&service, Request::CaptureStop).await.unwrap();
    (host, service)
}

#[tokio::test]
async fn shows_only_what_a_display_filter_lets_through() {
    let (_, service) = with_a_web_request().await;
    let ids = |reply: PacketsReply| reply.packets.iter().map(|p| p.id).collect::<Vec<_>>();
    let filtered = |filter: &str, before| PacketsRequest {
        after: 0,
        before,
        filter: filter.into(),
    };

    let web = shown(&service, filtered("http", None)).await;
    assert_eq!(web.matching, 3);
    assert_eq!(web.packets[0].stream, Some(HTTP));
    assert_eq!(web.packets[1].note, Some(Note::Retransmission));
    assert_eq!(ids(web), [2, 3, 4]);
    assert_eq!(
        ids(shown(&service, filtered("http", Some(4))).await),
        [2, 3]
    );
    let again = filtered("tcp.analysis.retransmission", None);
    assert_eq!(ids(shown(&service, again).await), [3]);

    let refused = service
        .handle(Request::CapturePackets(filtered("tcp.port ==", None)))
        .await
        .unwrap_err();
    assert_eq!(refused.code, "bad_display_filter");
    assert!(refused.detail.contains("a value is missing"));
}

#[tokio::test]
async fn follows_a_conversation() {
    let (_, service) = with_a_web_request().await;
    let Ok(Reply::CaptureFollow(reply)) = service
        .handle(Request::CaptureFollow(FollowRequest { stream: HTTP }))
        .await
    else {
        panic!("expected the conversation");
    };
    assert_eq!(reply.a, "192.168.50.23:51000");
    assert_eq!(reply.b, "192.168.50.1:80");
    assert_eq!(reply.parts.len(), 2);
    assert!(reply.parts[0].from_a);
    assert_eq!(reply.parts[0].data.len(), 2 * 18, "sent twice, shown once");
    assert!(reply.parts[1].data.ends_with("6869"));
}

#[tokio::test]
async fn sums_up_what_was_captured() {
    let (_, service) = with_a_web_request().await;
    let Ok(Reply::CaptureStatistics(reply)) = service
        .handle(Request::CaptureStatistics(StatisticsRequest {
            filter: "tcp".into(),
        }))
        .await
    else {
        panic!("expected statistics");
    };
    assert_eq!(reply.packets, 3);
    let names: Vec<_> = reply.protocols.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Ethernet", "IPv4", "TCP", "HTTP"]);
    assert_eq!(reply.conversations.len(), 1);
    assert_eq!(reply.conversations[0].packets_a_to_b, 2);
    assert_eq!(reply.conversations[0].protocol, "HTTP");
    assert_eq!(reply.notes[0].note, Note::Retransmission);
}

#[tokio::test]
async fn saves_some_of_the_packets_and_opens_them_again() {
    let (host, service) = with_a_web_request().await;
    let save = |filter: &str| {
        Request::CaptureSave(SaveRequest {
            filter: filter.into(),
            folder: r"C:\Work".into(),
        })
    };
    let Ok(Reply::CaptureSaved(saved)) = service.handle(save("http")).await else {
        panic!("expected the file");
    };
    assert_eq!(saved.packets, 3);
    assert_eq!(
        host.file(r"C:\Work", &saved.file.name).unwrap().len() as u64,
        saved.file.size
    );
    let nothing = service.handle(save("dns")).await.unwrap_err();
    assert_eq!(nothing.code, "no_packets");

    let open = |name: &str| {
        Request::CaptureOpen(OpenRequest {
            path: format!(r"C:\Work\{name}"),
        })
    };
    let opened = capture(&service, open(&saved.file.name)).await.unwrap();
    assert_eq!((opened.run, opened.packets, opened.kept), (2, 3, 3));
    assert!(!opened.partial);
    assert!(opened.opened.unwrap().ends_with(".pcap"));
    let list = packets(&service, 0).await;
    assert_eq!(list.packets[1].note, Some(Note::Retransmission));
    assert_eq!(list.packets[0].protocol, "HTTP");

    host.set_file(r"C:\Work", "notes.txt", b"not a capture", host_time());
    let refused = service.handle(open("notes.txt")).await.unwrap_err();
    assert_eq!(refused.code, "not_a_capture");
    let refused = service.handle(open("gone.pcap")).await.unwrap_err();
    assert_eq!(refused.code, "open_failed");

    let cleared = capture(&service, Request::CaptureClear).await.unwrap();
    assert_eq!((cleared.packets, cleared.opened), (0, None));
}

fn host_time() -> std::time::SystemTime {
    FakeHost::start_time()
}

#[tokio::test]
async fn a_running_capture_is_not_replaced_by_a_file() {
    let service = Service::new(host());
    start(&service, settings()).await.unwrap();
    for request in [
        Request::CaptureClear,
        Request::CaptureOpen(OpenRequest {
            path: r"C:\a.pcap".into(),
        }),
    ] {
        let refused = service.handle(request).await.unwrap_err();
        assert_eq!(refused.code, "capture_running");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn two_apps_starting_at_once_leave_one_capture_running() {
    for _ in 0..20 {
        let host = host();
        let service = Service::new(host.clone());
        let mut events = service.subscribe();
        let (one, other) = tokio::join!(start(&service, settings()), start(&service, settings()));
        assert!(one.is_ok() && other.is_ok());

        host.pass_packets(vec![arp()]);
        let now = until(&mut events, |s| s.packets == 1).await;
        assert!(now.running);
        let ended = capture(&service, Request::CaptureStop).await.unwrap();
        assert!(!ended.running);
        assert!(host.packet_capture().is_none());
    }
}
