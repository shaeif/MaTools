//! Seam 1: the TFTP Server through the service request interface, against
//! the fake host. A client's packets are injected as UDP datagrams; the
//! server's answers are read from what the fake recorded as sent.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use matools_host::Files;
use matools_host::adapters::{Adapter as HostAdapter, Ipv4Interface, LinkStatus};
use matools_host::fake::FakeHost;
use matools_host::firewall::RuleProtocol;
use matools_netlogic::tftp::{Direction, Packet, error};
use matools_protocol::tftp::{
    FileProtocol, TftpSettings, TftpState, TransferDirection, TransferStatus,
};
use matools_protocol::{ErrorReply, Event, Reply, Request};
use matools_service::Service;

const LAB: &str = "{22222222-2222-2222-2222-222222222222}";
const SERVER: Ipv4Addr = Ipv4Addr::new(192, 168, 50, 1);
const ROOT: &str = r"C:\TFTP";
/// A switch fetching or sending a file, from its own port.
const SWITCH: SocketAddr = SocketAddr::new(
    std::net::IpAddr::V4(Ipv4Addr::new(192, 168, 50, 20)),
    50_123,
);

fn host() -> Arc<FakeHost> {
    let host = Arc::new(FakeHost::new());
    host.set_adapters(vec![HostAdapter {
        id: LAB.into(),
        name: "Ethernet 2".into(),
        description: String::new(),
        status: LinkStatus::Up,
        speed_bps: Some(1_000_000_000),
        mac: None,
        dhcp: false,
        addresses: vec![Ipv4Interface {
            address: SERVER,
            prefix: 24,
        }],
        gateway: None,
        dns: vec![],
        dns_automatic: false,
    }]);
    host.add_folder(ROOT);
    host
}

fn settings() -> TftpSettings {
    TftpSettings {
        adapter_id: LAB.into(),
        root: ROOT.into(),
        allow_uploads: false,
        allow_overwrite: false,
        protocol: FileProtocol::Tftp,
        user_name: String::new(),
        password: String::new(),
    }
}

async fn tftp(service: &Service, request: Request) -> Result<TftpState, ErrorReply> {
    match service.handle(request).await? {
        Reply::TftpState(state) => Ok(state),
        other => panic!("expected the TFTP state, got {other:?}"),
    }
}

async fn running_with(settings: TftpSettings) -> (Arc<FakeHost>, Arc<Service>) {
    let host = host();
    let service = Service::new(host.clone());
    tftp(&service, Request::TftpSaveSettings(settings))
        .await
        .unwrap();
    tftp(&service, Request::TftpStart).await.unwrap();
    (host, service)
}

/// The client's view of one transfer: where the server answers from, and
/// what it has sent so far.
struct Client {
    host: Arc<FakeHost>,
    /// How many datagrams the server had sent when this client last looked.
    seen: usize,
    /// The server's port for this transfer, once known.
    server: Option<SocketAddr>,
}

impl Client {
    fn new(host: &Arc<FakeHost>) -> Client {
        Client {
            host: host.clone(),
            seen: host.recorded_udp_sent().len(),
            server: None,
        }
    }

    fn send_to_port_69(&self, packet: Packet) {
        assert!(
            self.host
                .deliver_udp(SWITCH, SocketAddr::from((SERVER, 69)), &packet.encode())
        );
    }

    fn send(&self, packet: Packet) {
        let server = self.server.expect("the transfer has started");
        assert!(self.host.deliver_udp(SWITCH, server, &packet.encode()));
    }

    /// The server's next packet to this client.
    async fn receive(&mut self) -> Packet {
        for _ in 0..500 {
            let sent = self.host.recorded_udp_sent();
            if let Some(index) = sent[self.seen..].iter().position(|d| d.to == SWITCH) {
                let datagram = &sent[self.seen + index];
                self.seen += index + 1;
                if self.server.is_none() {
                    assert_ne!(datagram.from.port(), 69, "transfers use their own port");
                    assert_eq!(datagram.from.ip(), SERVER);
                    self.server = Some(datagram.from);
                }
                return Packet::parse(&datagram.data).unwrap();
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        panic!("the server sent nothing");
    }
}

fn request(direction: Direction, file: &str, options: &[(&str, &str)]) -> Packet {
    Packet::Request {
        direction,
        file: file.into(),
        mode: "octet".into(),
        options: options
            .iter()
            .map(|(n, v)| (n.to_string(), v.to_string()))
            .collect(),
    }
}

/// 1300 bytes: two full 512-byte blocks and a short one.
fn firmware() -> Vec<u8> {
    (0..1300u32).map(|i| (i % 251) as u8).collect()
}

async fn finished(service: &Service) -> TftpState {
    for _ in 0..500 {
        let state = tftp(service, Request::TftpState).await.unwrap();
        if state
            .transfers
            .first()
            .is_some_and(|t| t.status != TransferStatus::Active)
        {
            return state;
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    panic!("the transfer didn't finish");
}

#[tokio::test]
async fn a_read_request_is_served_from_the_root_folder() {
    let (host, service) = running_with(settings()).await;
    host.set_file(
        format!(r"{ROOT}\firmware"),
        "c9300.bin",
        &firmware(),
        FakeHost::start_time(),
    );
    let mut client = Client::new(&host);

    client.send_to_port_69(request(Direction::Read, "firmware/c9300.bin", &[]));
    let mut received = Vec::new();
    for block in 1..=3u16 {
        let Packet::Data { block: got, data } = client.receive().await else {
            panic!("expected data");
        };
        assert_eq!(got, block);
        received.extend(data);
        client.send(Packet::Ack { block });
    }

    assert_eq!(received, firmware());
    let state = finished(&service).await;
    let transfer = &state.transfers[0];
    assert_eq!(transfer.file, "firmware/c9300.bin");
    assert_eq!(transfer.direction, TransferDirection::Download);
    assert_eq!(transfer.client, Ipv4Addr::new(192, 168, 50, 20));
    assert_eq!(transfer.size, Some(1300));
    assert_eq!(transfer.transferred, 1300);
    assert_eq!(transfer.status, TransferStatus::Done);
}

#[tokio::test]
async fn options_are_agreed_before_the_data() {
    let (host, _service) = running_with(settings()).await;
    host.set_file(ROOT, "pxelinux.0", &firmware(), FakeHost::start_time());
    let mut client = Client::new(&host);

    client.send_to_port_69(request(
        Direction::Read,
        "/pxelinux.0",
        &[("blksize", "1024"), ("tsize", "0")],
    ));

    assert_eq!(
        client.receive().await,
        Packet::OptionAck {
            options: vec![
                ("blksize".into(), "1024".into()),
                ("tsize".into(), "1300".into())
            ]
        }
    );
    client.send(Packet::Ack { block: 0 });
    let Packet::Data { block: 1, data } = client.receive().await else {
        panic!("expected the first block");
    };
    assert_eq!(data.len(), 1024);
}

#[tokio::test]
async fn files_outside_the_root_or_missing_are_refused() {
    let (host, service) = running_with(settings()).await;
    host.set_file(r"C:\", "secret.txt", b"secret", FakeHost::start_time());

    for (file, code) in [
        ("../secret.txt", error::ACCESS_VIOLATION),
        (r"C:\secret.txt", error::ACCESS_VIOLATION),
        ("missing.bin", error::FILE_NOT_FOUND),
    ] {
        let mut client = Client::new(&host);
        client.send_to_port_69(request(Direction::Read, file, &[]));

        let Packet::Error { code: got, .. } = client.receive().await else {
            panic!("expected an error for {file}");
        };
        assert_eq!(got, code, "{file}");
    }
    let state = finished(&service).await;
    assert_eq!(state.transfers[0].status, TransferStatus::Failed);
    assert_eq!(state.transfers[0].error.as_deref(), Some("File not found"));
}

#[tokio::test]
async fn uploads_are_refused_unless_allowed() {
    let (host, _service) = running_with(settings()).await;
    let mut client = Client::new(&host);

    client.send_to_port_69(request(Direction::Write, "switch1.cfg", &[]));

    let Packet::Error { code, .. } = client.receive().await else {
        panic!("expected an error");
    };
    assert_eq!(code, error::ACCESS_VIOLATION);
    assert!(host.file(ROOT, "switch1.cfg").is_none());
}

#[tokio::test]
async fn an_allowed_upload_is_written_to_the_root_folder() {
    let (host, service) = running_with(TftpSettings {
        allow_uploads: true,
        ..settings()
    })
    .await;
    let config = b"hostname switch1\r\n".repeat(40);
    let mut client = Client::new(&host);

    client.send_to_port_69(request(Direction::Write, "backups/switch1.cfg", &[]));
    assert_eq!(client.receive().await, Packet::Ack { block: 0 });
    for (index, chunk) in config.chunks(512).enumerate() {
        let block = index as u16 + 1;
        client.send(Packet::Data {
            block,
            data: chunk.to_vec(),
        });
        assert_eq!(client.receive().await, Packet::Ack { block });
    }

    assert_eq!(
        host.file(format!(r"{ROOT}\backups"), "switch1.cfg"),
        Some(config.clone())
    );
    let transfer = finished(&service).await.transfers[0].clone();
    assert_eq!(transfer.direction, TransferDirection::Upload);
    assert_eq!(transfer.transferred, config.len() as u64);
    assert_eq!(transfer.status, TransferStatus::Done);
}

#[tokio::test]
async fn an_upload_never_replaces_a_file_unless_allowed() {
    let (host, service) = running_with(TftpSettings {
        allow_uploads: true,
        ..settings()
    })
    .await;
    host.set_file(ROOT, "switch1.cfg", b"old", FakeHost::start_time());
    let mut client = Client::new(&host);

    client.send_to_port_69(request(Direction::Write, "switch1.cfg", &[]));
    let Packet::Error { code, .. } = client.receive().await else {
        panic!("expected an error");
    };
    assert_eq!(code, error::FILE_EXISTS);
    assert_eq!(host.file(ROOT, "switch1.cfg"), Some(b"old".to_vec()));

    tftp(
        &service,
        Request::TftpSaveSettings(TftpSettings {
            allow_uploads: true,
            allow_overwrite: true,
            ..settings()
        }),
    )
    .await
    .unwrap();
    let mut client = Client::new(&host);
    client.send_to_port_69(request(Direction::Write, "switch1.cfg", &[]));
    assert_eq!(client.receive().await, Packet::Ack { block: 0 });
    client.send(Packet::Data {
        block: 1,
        data: b"new".to_vec(),
    });
    assert_eq!(client.receive().await, Packet::Ack { block: 1 });

    assert_eq!(host.file(ROOT, "switch1.cfg"), Some(b"new".to_vec()));
}

#[tokio::test]
async fn an_upload_that_fails_part_way_keeps_the_file_it_would_replace() {
    let (host, service) = running_with(TftpSettings {
        allow_uploads: true,
        allow_overwrite: true,
        ..settings()
    })
    .await;
    host.set_file(ROOT, "switch1.cfg", b"old", FakeHost::start_time());
    let mut client = Client::new(&host);
    client.send_to_port_69(request(Direction::Write, "switch1.cfg", &[]));
    assert_eq!(client.receive().await, Packet::Ack { block: 0 });
    client.send(Packet::Data {
        block: 1,
        data: firmware()[..512].to_vec(),
    });
    assert_eq!(client.receive().await, Packet::Ack { block: 1 });

    let state = tftp(&service, Request::TftpStop).await.unwrap();

    assert_eq!(state.transfers[0].status, TransferStatus::Failed);
    assert_eq!(host.file(ROOT, "switch1.cfg"), Some(b"old".to_vec()));
    assert_eq!(host.list_files(Path::new(ROOT)).unwrap().len(), 1);
}

#[tokio::test]
async fn a_new_upload_that_fails_part_way_leaves_nothing() {
    let (host, service) = running_with(TftpSettings {
        allow_uploads: true,
        ..settings()
    })
    .await;
    let mut client = Client::new(&host);
    client.send_to_port_69(request(Direction::Write, "switch1.cfg", &[]));
    assert_eq!(client.receive().await, Packet::Ack { block: 0 });
    client.send(Packet::Data {
        block: 1,
        data: firmware()[..512].to_vec(),
    });
    assert_eq!(client.receive().await, Packet::Ack { block: 1 });

    tftp(&service, Request::TftpStop).await.unwrap();

    assert_eq!(host.list_files(Path::new(ROOT)).unwrap(), vec![]);
}

#[tokio::test]
async fn transfers_are_announced_as_they_start_and_end() {
    let (host, service) = running_with(settings()).await;
    host.set_file(ROOT, "boot.bin", b"tiny", FakeHost::start_time());
    let mut events = service.subscribe();
    let mut client = Client::new(&host);

    client.send_to_port_69(request(Direction::Read, "boot.bin", &[]));
    client.receive().await;
    client.send(Packet::Ack { block: 1 });
    finished(&service).await;

    let mut statuses = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let Event::TftpTransfer(transfer) = event {
            statuses.push((transfer.status, transfer.transferred));
        }
    }
    assert_eq!(
        statuses,
        vec![(TransferStatus::Active, 0), (TransferStatus::Done, 4)]
    );
}

#[tokio::test]
async fn starting_and_stopping_manage_the_firewall_rule() {
    let (host, service) = running_with(settings()).await;

    let added = host.recorded_firewall_rule_additions();
    let rule = added.last().unwrap();
    assert_eq!(rule.name, "MaTools – File Server");
    assert_eq!(rule.protocol, RuleProtocol::Udp(69));
    assert_eq!(rule.interface.as_deref(), Some("Ethernet 2"));
    assert!(host.udp_bound(SocketAddr::from((SERVER, 69))));

    let state = tftp(&service, Request::TftpStop).await.unwrap();

    assert!(!state.running);
    assert!(
        !host
            .firewall_rules()
            .contains(&"MaTools – File Server".to_string())
    );
    assert!(!host.udp_bound(SocketAddr::from((SERVER, 69))));
}

#[tokio::test]
async fn stopping_ends_a_transfer_in_progress() {
    let (host, service) = running_with(settings()).await;
    host.set_file(ROOT, "big.bin", &firmware(), FakeHost::start_time());
    let mut client = Client::new(&host);
    client.send_to_port_69(request(Direction::Read, "big.bin", &[]));
    client.receive().await;

    let state = tftp(&service, Request::TftpStop).await.unwrap();

    assert_eq!(state.transfers[0].status, TransferStatus::Failed);
    assert!(!host.udp_bound(client.server.unwrap()));
}

#[tokio::test]
async fn needs_settings_and_an_existing_root_folder() {
    let host = host();
    let service = Service::new(host.clone());
    assert_eq!(
        tftp(&service, Request::TftpStart).await.unwrap_err().code,
        "no_settings"
    );

    tftp(
        &service,
        Request::TftpSaveSettings(TftpSettings {
            root: r"D:\Nowhere".into(),
            ..settings()
        }),
    )
    .await
    .unwrap();

    assert_eq!(
        tftp(&service, Request::TftpStart).await.unwrap_err().code,
        "root_not_found"
    );
}

#[tokio::test]
async fn a_relative_root_folder_is_refused() {
    let service = Service::new(host());

    let refused = tftp(
        &service,
        Request::TftpSaveSettings(TftpSettings {
            root: "tftp".into(),
            ..settings()
        }),
    )
    .await
    .unwrap_err();

    assert_eq!(refused.code, "invalid_folder");
}

#[tokio::test]
async fn a_port_another_program_holds_is_reported() {
    let host = host();
    host.set_udp_in_use(SocketAddr::from((SERVER, 69)));
    let service = Service::new(host.clone());
    tftp(&service, Request::TftpSaveSettings(settings()))
        .await
        .unwrap();

    let refused = tftp(&service, Request::TftpStart).await.unwrap_err();

    assert_eq!(refused.code, "port_in_use");
}

#[tokio::test]
async fn one_client_cannot_start_transfers_without_end() {
    let (host, service) = running_with(settings()).await;
    host.set_file(ROOT, "boot.bin", &firmware(), FakeHost::start_time());
    let client = Client::new(&host);

    for _ in 0..100 {
        client.send_to_port_69(request(Direction::Read, "boot.bin", &[("timeout", "255")]));
    }
    let mut ports = std::collections::HashSet::new();
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(1)).await;
        ports.extend(host.recorded_udp_sent().iter().map(|d| d.from));
    }

    assert_eq!(ports.len(), 32, "transfers going on at once");
    drop(service);
}
