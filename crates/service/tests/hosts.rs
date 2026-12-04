//! Seam 1: Hosts File through the service request interface, against the
//! fake host's hosts file.

use std::sync::Arc;

use matools_host::fake::FakeHost;
use matools_protocol::hosts::{HostsEntry, HostsState, SaveReply, SaveRequest};
use matools_protocol::{ErrorReply, Reply, Request};
use matools_service::Service;

const FILE: &str = "# Copyright (c) 1993-2009 Microsoft Corp.\r\n#\r\n#      102.54.94.97     rhino.acme.com          # source server\r\n\r\n192.168.50.20\tprinter.lab\t# office printer\r\n192.168.50.150  nas.lab\r\n#10.0.0.5 old-server.lab # moved\r\n";

fn with_file(bytes: &[u8]) -> (Arc<FakeHost>, Arc<Service>) {
    let host = Arc::new(FakeHost::new());
    host.set_hosts(bytes);
    let service = Service::new(host.clone());
    (host, service)
}

async fn state(service: &Service) -> HostsState {
    match service.handle(Request::HostsState).await.unwrap() {
        Reply::HostsState(state) => state,
        other => panic!("expected the hosts state, got {other:?}"),
    }
}

async fn save(service: &Service, request: SaveRequest) -> Result<SaveReply, ErrorReply> {
    match service.handle(Request::HostsSave(request)).await? {
        Reply::HostsSaved(reply) => Ok(reply),
        other => panic!("expected the saved reply, got {other:?}"),
    }
}

fn new_entry(address: &str, name: &str, comment: Option<&str>) -> HostsEntry {
    HostsEntry {
        line: None,
        enabled: true,
        address: address.parse().unwrap(),
        names: vec![name.into()],
        comment: comment.map(str::to_string),
    }
}

#[tokio::test]
async fn lists_the_entries_and_not_the_examples() {
    let (_host, service) = with_file(FILE.as_bytes());

    let state = state(&service).await;

    let summary: Vec<(Option<usize>, bool, String, Option<String>)> = state
        .entries
        .iter()
        .map(|e| (e.line, e.enabled, e.names.join(" "), e.comment.clone()))
        .collect();
    assert_eq!(
        summary,
        [
            (
                Some(4),
                true,
                "printer.lab".into(),
                Some("office printer".into())
            ),
            (Some(5), true, "nas.lab".into(), None),
            (
                Some(6),
                false,
                "old-server.lab".into(),
                Some("moved".into())
            ),
        ]
    );
}

#[tokio::test]
async fn saving_switches_removes_and_adds_without_touching_other_lines() {
    let (host, service) = with_file(FILE.as_bytes());
    let mut entries = state(&service).await.entries;
    let version = state(&service).await.version;
    entries[0].enabled = false; // printer.lab
    entries.remove(1); // nas.lab
    entries[1].enabled = true; // old-server.lab
    entries.push(new_entry(
        "192.168.50.3",
        "access-sw-02.lab",
        Some("new switch"),
    ));

    let reply = save(
        &service,
        SaveRequest {
            version,
            entries,
            flush_dns: false,
        },
    )
    .await
    .unwrap();

    let expected = "# Copyright (c) 1993-2009 Microsoft Corp.\r\n#\r\n#      102.54.94.97     rhino.acme.com          # source server\r\n\r\n#192.168.50.20\tprinter.lab\t# office printer\r\n10.0.0.5 old-server.lab # moved\r\n192.168.50.3\taccess-sw-02.lab\t# new switch\r\n";
    assert_eq!(String::from_utf8(host.hosts()).unwrap(), expected);
    assert_eq!(reply.state.entries.len(), 3);
    assert_eq!(reply.dns_flushed, None);
}

#[tokio::test]
async fn a_backup_is_written_before_every_save() {
    let (host, service) = with_file(FILE.as_bytes());
    let first = state(&service).await;

    let reply = save(
        &service,
        SaveRequest {
            version: first.version,
            entries: first.entries,
            flush_dns: false,
        },
    )
    .await
    .unwrap();
    let second = state(&service).await;
    save(
        &service,
        SaveRequest {
            version: second.version,
            entries: Vec::new(),
            flush_dns: false,
        },
    )
    .await
    .unwrap();

    assert_eq!(reply.backup, "hosts.bak");
    assert_eq!(
        host.hosts_backups(),
        [FILE.as_bytes().to_vec(), FILE.as_bytes().to_vec()]
    );
}

#[tokio::test]
async fn dns_is_flushed_after_saving_when_asked() {
    let (host, service) = with_file(FILE.as_bytes());
    let now = state(&service).await;

    let reply = save(
        &service,
        SaveRequest {
            version: now.version,
            entries: now.entries,
            flush_dns: true,
        },
    )
    .await
    .unwrap();

    assert_eq!(reply.dns_flushed, Some(true));
    assert_eq!(host.recorded_fixes(), ["flush_dns"]);
}

#[tokio::test]
async fn a_failed_flush_is_reported_but_the_save_stands() {
    let (host, service) = with_file(FILE.as_bytes());
    host.set_failing("flush_dns");
    let now = state(&service).await;

    let reply = save(
        &service,
        SaveRequest {
            version: now.version,
            entries: vec![new_entry("10.1.1.1", "x.lab", None)],
            flush_dns: true,
        },
    )
    .await
    .unwrap();

    assert_eq!(reply.dns_flushed, Some(false));
    assert!(
        String::from_utf8(host.hosts())
            .unwrap()
            .ends_with("10.1.1.1\tx.lab\r\n")
    );
}

#[tokio::test]
async fn a_file_changed_since_it_was_read_is_not_overwritten() {
    let (host, service) = with_file(FILE.as_bytes());
    let now = state(&service).await;
    host.set_hosts(b"127.0.0.1 edited-by-hand\r\n");

    let error = save(
        &service,
        SaveRequest {
            version: now.version,
            entries: now.entries,
            flush_dns: false,
        },
    )
    .await
    .unwrap_err();

    assert_eq!(error.code, "changed_on_disk");
    assert_eq!(host.hosts(), b"127.0.0.1 edited-by-hand\r\n");
    assert!(host.hosts_backups().is_empty());
}

#[tokio::test]
async fn bad_entries_are_refused_before_anything_is_written() {
    let (host, service) = with_file(FILE.as_bytes());
    let version = state(&service).await.version;

    for (entry, code) in [
        (new_entry("10.0.0.1", "two words", None), "invalid_name"),
        (
            HostsEntry {
                names: vec![],
                ..new_entry("10.0.0.1", "x", None)
            },
            "invalid_name",
        ),
        (
            new_entry("10.0.0.1", "x.lab", Some("one\nline")),
            "invalid_comment",
        ),
        (
            HostsEntry {
                line: Some(0),
                ..new_entry("10.0.0.1", "x.lab", None)
            },
            "unknown_entry",
        ),
    ] {
        let error = save(
            &service,
            SaveRequest {
                version: version.clone(),
                entries: vec![entry],
                flush_dns: false,
            },
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, code);
    }
    assert_eq!(host.hosts(), FILE.as_bytes());
}

#[tokio::test]
async fn a_save_windows_refuses_says_so() {
    let (host, service) = with_file(FILE.as_bytes());
    host.set_failing("write_hosts");
    let now = state(&service).await;

    let error = save(
        &service,
        SaveRequest {
            version: now.version,
            entries: now.entries,
            flush_dns: false,
        },
    )
    .await
    .unwrap_err();

    assert_eq!(error.code, "not_allowed");
}

#[tokio::test]
async fn a_file_that_is_not_utf8_keeps_its_bytes() {
    let ansi = b"# Caf\xE9 server\r\n10.0.0.9 cafe.lab\r\n";
    let (host, service) = with_file(ansi);
    let now = state(&service).await;

    save(
        &service,
        SaveRequest {
            version: now.version,
            entries: vec![],
            flush_dns: false,
        },
    )
    .await
    .unwrap();

    assert_eq!(host.hosts(), b"# Caf\xE9 server\r\n");
}
