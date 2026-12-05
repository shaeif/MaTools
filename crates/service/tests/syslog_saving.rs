//! Seam 1: saving syslog messages to files (new file every day, hour or
//! 10 MB; old files deleted), through the service request interface against
//! the fake host.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use matools_host::User;
use matools_host::adapters::{Adapter as HostAdapter, Ipv4Interface, LinkStatus};
use matools_host::fake::FakeHost;
use matools_protocol::syslog::{
    NewFile, SaveSettings, StartRequest, SyslogMessage, SyslogState, WritingFile,
};
use matools_protocol::{ErrorReply, Reply, Request};
use matools_service::{Caller, Service};

const ETHERNET: &str = "{11111111-1111-1111-1111-111111111111}";
const ADDRESS: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 23);
const FOLDER: &str = r"C:\Logs\Syslog";
const DAY: Duration = Duration::from_secs(86_400);

fn service() -> (Arc<FakeHost>, Arc<Service>) {
    let host = Arc::new(FakeHost::new());
    host.set_adapters(vec![HostAdapter {
        id: ETHERNET.into(),
        name: "Ethernet".into(),
        description: String::new(),
        status: LinkStatus::Up,
        speed_bps: None,
        mac: None,
        dhcp: false,
        addresses: vec![Ipv4Interface {
            address: ADDRESS,
            prefix: 24,
        }],
        gateway: None,
        dns: vec![],
        dns_automatic: false,
    }]);
    let service = Service::new(host.clone());
    (host, service)
}

async fn syslog(service: &Service, request: Request) -> Result<SyslogState, ErrorReply> {
    match service.handle(request).await? {
        Reply::SyslogState(state) => Ok(state),
        other => panic!("expected the syslog state, got {other:?}"),
    }
}

fn saving(new_file: NewFile, keep_days: Option<u32>) -> Request {
    Request::SyslogSetSaving(SaveSettings {
        enabled: true,
        folder: FOLDER.into(),
        new_file,
        keep_days,
    })
}

async fn start(service: &Service) {
    syslog(
        service,
        Request::SyslogStart(StartRequest {
            adapter_id: ETHERNET.into(),
        }),
    )
    .await
    .unwrap();
}

/// A device sends `text`; returns once the service has taken it in.
async fn send(host: &FakeHost, service: &Service, text: &[u8]) {
    let before = messages(service).await.len();
    assert!(host.deliver_udp(
        SocketAddr::from(([192, 168, 1, 50], 51_000)),
        SocketAddr::from((ADDRESS, 514)),
        text,
    ));
    for _ in 0..500 {
        if messages(service).await.len() > before {
            return;
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    panic!("the message never arrived");
}

async fn messages(service: &Service) -> Vec<SyslogMessage> {
    match service.handle(Request::SyslogMessages).await.unwrap() {
        Reply::SyslogMessages(reply) => reply.messages,
        other => panic!("expected messages, got {other:?}"),
    }
}

fn text(host: &FakeHost, name: &str) -> String {
    String::from_utf8(host.file(FOLDER, name).expect("the file")).unwrap()
}

#[tokio::test]
async fn saving_is_off_at_first() {
    let (_host, service) = service();

    let state = syslog(&service, Request::SyslogState).await.unwrap();

    assert_eq!(
        state.saving,
        SaveSettings {
            enabled: false,
            folder: FOLDER.into(),
            new_file: NewFile::EveryDay,
            keep_days: Some(30),
        }
    );
    assert_eq!(state.writing, None);
}

#[tokio::test]
async fn nothing_is_written_while_saving_is_off() {
    let (host, service) = service();
    start(&service).await;

    send(&host, &service, b"<11>not saved").await;

    assert!(host.file_names(FOLDER).is_empty());
}

#[tokio::test]
async fn writes_each_message_to_the_days_file_in_local_time() {
    let (host, service) = service();
    host.set_utc_offset(3600);
    syslog(&service, saving(NewFile::EveryDay, Some(30)))
        .await
        .unwrap();
    start(&service).await;

    send(
        &host,
        &service,
        b"<187>52: core-sw-01: *Mar  1 00:12:34.567: %LINK-3-UPDOWN: Gi1/0/12 down",
    )
    .await;
    send(&host, &service, b"<14>second").await;

    let expected = "2026-01-01 01:00:00\t192.168.1.50\tcore-sw-01\terror\t%LINK-3-UPDOWN: Gi1/0/12 down\r\n\
                    2026-01-01 01:00:00\t192.168.1.50\t192.168.1.50\tinfo\tsecond\r\n";
    assert_eq!(text(&host, "syslog-2026-01-01.log"), expected);
    let state = syslog(&service, Request::SyslogState).await.unwrap();
    assert_eq!(
        state.writing,
        Some(WritingFile {
            name: "syslog-2026-01-01.log".into(),
            size: expected.len() as u64,
        })
    );
}

#[tokio::test]
async fn starts_a_new_file_every_hour() {
    let (host, service) = service();
    syslog(&service, saving(NewFile::EveryHour, None))
        .await
        .unwrap();
    start(&service).await;

    send(&host, &service, b"<14>at midnight").await;
    host.advance(Duration::from_secs(3600));
    send(&host, &service, b"<14>an hour later").await;

    assert_eq!(
        host.file_names(FOLDER),
        ["syslog-2026-01-01-00.log", "syslog-2026-01-01-01.log"]
    );
    assert!(text(&host, "syslog-2026-01-01-01.log").ends_with("an hour later\r\n"));
}

#[tokio::test]
async fn starts_a_new_file_at_10_mb() {
    let (host, service) = service();
    syslog(&service, saving(NewFile::At10Mb, None))
        .await
        .unwrap();
    start(&service).await;
    let mut big = b"<14>".to_vec();
    big.extend(std::iter::repeat_n(b'x', 60_000));

    while host.file_names(FOLDER).len() < 2 {
        send(&host, &service, &big).await;
        host.advance(Duration::from_secs(1));
    }

    let names = host.file_names(FOLDER);
    assert_eq!(names[0], "syslog-2026-01-01-000000.log");
    let first = host.file(FOLDER, &names[0]).unwrap().len();
    assert!(
        (10 * 1024 * 1024..10 * 1024 * 1024 + 61_000).contains(&first),
        "{first} bytes"
    );
}

#[tokio::test]
async fn deletes_its_files_older_than_the_period_to_keep_them() {
    let (host, service) = service();
    let now = FakeHost::start_time();
    host.set_file(FOLDER, "syslog-2025-11-20.log", b"old", now - DAY * 42);
    host.set_file(FOLDER, "syslog-2025-12-20.log", b"recent", now - DAY * 12);
    host.set_file(FOLDER, "notes.txt", b"not ours", now - DAY * 400);

    syslog(&service, saving(NewFile::EveryDay, Some(30)))
        .await
        .unwrap();

    assert_eq!(
        host.file_names(FOLDER),
        ["notes.txt", "syslog-2025-12-20.log"]
    );
}

#[tokio::test]
async fn deletes_expired_files_when_a_new_file_starts() {
    let (host, service) = service();
    syslog(&service, saving(NewFile::EveryDay, Some(7)))
        .await
        .unwrap();
    start(&service).await;
    send(&host, &service, b"<14>day one").await;

    host.advance(DAY * 8);
    send(&host, &service, b"<14>a week later").await;

    assert_eq!(host.file_names(FOLDER), ["syslog-2026-01-09.log"]);
}

#[tokio::test]
async fn keeps_every_file_when_told_to() {
    let (host, service) = service();
    let now = FakeHost::start_time();
    host.set_file(
        FOLDER,
        "syslog-2020-01-01.log",
        b"ancient",
        now - DAY * 2000,
    );

    syslog(&service, saving(NewFile::EveryDay, None))
        .await
        .unwrap();

    assert_eq!(host.file_names(FOLDER), ["syslog-2020-01-01.log"]);
}

#[tokio::test]
async fn a_folder_that_cannot_be_written_is_reported() {
    let (host, service) = service();
    host.set_folder_read_only(FOLDER);
    syslog(&service, saving(NewFile::EveryDay, Some(30)))
        .await
        .unwrap();
    start(&service).await;

    send(&host, &service, b"<14>lost").await;

    let state = syslog(&service, Request::SyslogState).await.unwrap();
    assert!(state.save_failed);
    assert_eq!(state.writing, None);
    assert_eq!(messages(&service).await.len(), 1, "still received");
}

#[tokio::test]
async fn the_folder_must_be_a_full_path() {
    let (_host, service) = service();

    let error = syslog(
        &service,
        Request::SyslogSetSaving(SaveSettings {
            enabled: true,
            folder: "Logs".into(),
            new_file: NewFile::EveryDay,
            keep_days: Some(30),
        }),
    )
    .await
    .unwrap_err();

    assert_eq!(error.code, "invalid_folder");
}

#[tokio::test]
async fn the_saving_settings_are_remembered_after_a_restart() {
    let (host, service) = service();
    syslog(&service, saving(NewFile::EveryHour, Some(7)))
        .await
        .unwrap();
    start(&service).await;
    drop(service);

    let restarted = Service::new(host.clone());
    let state = syslog(&restarted, Request::SyslogState).await.unwrap();

    assert_eq!(state.saving.new_file, NewFile::EveryHour);
    assert_eq!(state.saving.keep_days, Some(7));
    assert!(state.saving.enabled);
    assert_eq!(state.adapter_id.as_deref(), Some(ETHERNET));
}

// ---- Whose rights ----

const ALICE: &str = "S-1-5-21-1000-2000-3000-1001";

#[tokio::test]
async fn messages_are_saved_with_the_rights_of_the_user_who_set_up_saving() {
    let (host, service) = service();
    host.set_folder_off_limits(ALICE, FOLDER);
    let alice = Caller::User(User::named(ALICE));
    service
        .handle_from(&alice, saving(NewFile::EveryDay, None))
        .await
        .unwrap();
    service
        .handle_from(
            &alice,
            Request::SyslogStart(StartRequest {
                adapter_id: ETHERNET.into(),
            }),
        )
        .await
        .unwrap();

    send(&host, &service, b"<14>link up").await;

    assert!(host.file_names(FOLDER).is_empty());
    assert!(
        syslog(&service, Request::SyslogState)
            .await
            .unwrap()
            .save_failed
    );
}

#[tokio::test]
async fn messages_are_never_saved_in_windows_own_folders() {
    let (_host, service) = service();

    let refused = syslog(
        &service,
        Request::SyslogSetSaving(SaveSettings {
            enabled: true,
            folder: r"C:\Windows\Logs".into(),
            new_file: NewFile::EveryDay,
            keep_days: None,
        }),
    )
    .await
    .unwrap_err();

    assert_eq!(refused.code, "system_folder");
}
