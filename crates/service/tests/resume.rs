//! Seam 1: servers come back after the service restarts for an update. The
//! setup program asks the service to remember its running servers before
//! stopping it; the new service starts them again from their saved
//! settings, if it starts soon enough.

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use matools_host::adapters::{Adapter as HostAdapter, Ipv4Interface, LinkStatus};
use matools_host::fake::FakeHost;
use matools_host::{Storage, User};
use matools_protocol::service::Server;
use matools_protocol::tftp::{FileProtocol, TftpSettings};
use matools_protocol::{Reply, Request, neighbors, syslog};
use matools_service::{Caller, Service};

const LAB: &str = "{22222222-2222-2222-2222-222222222222}";

fn host() -> Arc<FakeHost> {
    let host = Arc::new(FakeHost::new());
    host.set_adapters(vec![HostAdapter {
        id: LAB.into(),
        name: "Ethernet".into(),
        description: "Intel(R) Ethernet Connection I219-V".into(),
        status: LinkStatus::Up,
        speed_bps: Some(1_000_000_000),
        mac: Some("3C-7C-3F-11-22-33".into()),
        dhcp: false,
        addresses: vec![Ipv4Interface {
            address: Ipv4Addr::new(192, 168, 50, 1),
            prefix: 24,
        }],
        gateway: None,
        dns: vec![],
        dns_automatic: false,
    }]);
    host
}

async fn running(service: &Service) -> Vec<Server> {
    match service.handle(Request::RunningServers).await.unwrap() {
        Reply::RunningServers(reply) => reply.running,
        other => panic!("expected the running servers, got {other:?}"),
    }
}

/// Starts Syslog and Neighbor Discovery on the lab adapter.
async fn start_servers(service: &Service) {
    service
        .handle(Request::SyslogStart(syslog::StartRequest {
            adapter_id: LAB.into(),
        }))
        .await
        .unwrap();
    service
        .handle(Request::NeighborsStart(neighbors::StartRequest {
            adapter_id: LAB.into(),
        }))
        .await
        .unwrap();
}

/// The old service remembers its servers, then goes (its servers end with
/// its process).
async fn remember_and_stop(service: &Service) -> Vec<Server> {
    let remembered = match service.handle(Request::RememberServers).await.unwrap() {
        Reply::RunningServers(reply) => reply.running,
        other => panic!("expected the remembered servers, got {other:?}"),
    };
    service.handle(Request::SyslogStop).await.unwrap();
    service.handle(Request::NeighborsStop).await.unwrap();
    remembered
}

#[tokio::test(start_paused = true)]
async fn servers_running_before_an_update_come_back_after_the_restart() {
    let host = host();
    let old = Service::new(host.clone());
    start_servers(&old).await;

    let remembered = remember_and_stop(&old).await;
    assert_eq!(remembered, [Server::Syslog, Server::Neighbors]);
    host.advance(Duration::from_secs(30));
    let new = Service::new(host.clone());
    new.resume_servers().await;

    assert_eq!(running(&new).await, [Server::Syslog, Server::Neighbors]);
}

#[tokio::test(start_paused = true)]
async fn servers_come_back_only_once() {
    let host = host();
    let old = Service::new(host.clone());
    start_servers(&old).await;
    remember_and_stop(&old).await;
    let new = Service::new(host.clone());
    new.resume_servers().await;
    new.handle(Request::SyslogStop).await.unwrap();
    new.handle(Request::NeighborsStop).await.unwrap();

    let restarted_later = Service::new(host);
    restarted_later.resume_servers().await;

    assert!(running(&restarted_later).await.is_empty());
}

#[tokio::test(start_paused = true)]
async fn servers_remembered_long_ago_do_not_come_back() {
    let host = host();
    let old = Service::new(host.clone());
    start_servers(&old).await;
    remember_and_stop(&old).await;

    host.advance(Duration::from_secs(11 * 60));
    let new = Service::new(host);
    new.resume_servers().await;

    assert!(running(&new).await.is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_server_that_cannot_start_again_does_not_stop_the_others() {
    let host = host();
    let old = Service::new(host.clone());
    start_servers(&old).await;
    remember_and_stop(&old).await;

    // Another program took the syslog port meanwhile.
    host.set_udp_in_use("192.168.50.1:514".parse().unwrap());
    let new = Service::new(host);
    new.resume_servers().await;

    assert_eq!(running(&new).await, [Server::Neighbors]);
}

#[tokio::test(start_paused = true)]
async fn an_ordinary_start_starts_no_servers() {
    let host = host();
    let old = Service::new(host.clone());
    start_servers(&old).await;
    old.handle(Request::SyslogStop).await.unwrap();
    old.handle(Request::NeighborsStop).await.unwrap();

    let new = Service::new(host);
    new.resume_servers().await;

    assert!(running(&new).await.is_empty());
}

// ---- The File Server comes back as its user ----

const ALICE: &str = "S-1-5-21-1000-2000-3000-1001";
const ROOT: &str = r"C:\Files";

/// The old service, with the File Server started by Alice, remembered for
/// the update and stopped.
async fn file_server_remembered(host: &Arc<FakeHost>) {
    host.add_folder(ROOT);
    let old = Service::new(host.clone());
    let alice = Caller::User(User::named(ALICE));
    let settings = TftpSettings {
        adapter_id: LAB.into(),
        root: ROOT.into(),
        allow_uploads: false,
        allow_overwrite: false,
        protocol: FileProtocol::Tftp,
        user_name: String::new(),
        password: String::new(),
    };
    old.handle_from(&alice, Request::TftpSaveSettings(settings))
        .await
        .unwrap();
    old.handle_from(&alice, Request::TftpStart).await.unwrap();
    old.handle(Request::RememberServers).await.unwrap();
    old.handle(Request::TftpStop).await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn the_file_server_comes_back_as_its_user_when_they_are_signed_in() {
    let host = host();
    host.sign_in(ALICE);
    file_server_remembered(&host).await;
    let new = Service::new(host.clone());
    new.resume_servers().await;

    assert_eq!(running(&new).await, [Server::Tftp]);
}

#[tokio::test(start_paused = true)]
async fn the_file_server_stays_off_when_its_user_is_not_signed_in() {
    let host = host();
    file_server_remembered(&host).await;
    let new = Service::new(host.clone());
    new.resume_servers().await;

    assert!(running(&new).await.is_empty());
}

#[tokio::test(start_paused = true)]
async fn the_file_server_comes_back_with_its_users_rights() {
    let host = host();
    host.sign_in(ALICE);
    file_server_remembered(&host).await;
    host.set_folder_off_limits(ALICE, ROOT);
    let new = Service::new(host.clone());
    new.resume_servers().await;

    assert!(
        running(&new).await.is_empty(),
        "Alice can't open the root now"
    );
}

#[tokio::test(start_paused = true)]
async fn a_file_server_remembered_by_an_older_service_stays_off() {
    let host = host();
    host.add_folder(ROOT);
    let old = Service::new(host.clone());
    old.handle(Request::TftpSaveSettings(TftpSettings {
        adapter_id: LAB.into(),
        root: ROOT.into(),
        allow_uploads: false,
        allow_overwrite: false,
        protocol: FileProtocol::Tftp,
        user_name: String::new(),
        password: String::new(),
    }))
    .await
    .unwrap();
    // 0.2.9 and earlier remembered no users.
    host.save(
        "resume",
        r#"{"version":1,"saved_at_ms":1767225600000,"servers":["tftp"]}"#,
    )
    .unwrap();
    let new = Service::new(host.clone());
    new.resume_servers().await;

    assert!(running(&new).await.is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_record_nobody_saved_cannot_start_the_file_server_as_the_service() {
    let host = host();
    host.add_folder(ROOT);
    let settings = serde_json::json!({ "version": 1, "settings": {
        "adapter_id": LAB, "root": ROOT, "allow_uploads": true, "protocol": "http",
    }});
    let now = FakeHost::start_time()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    for (saved_at_ms, user) in [(now, None), (now + 86_400_000, Some(ALICE))] {
        host.sign_in(ALICE);
        host.set_document("tftp", &settings.to_string());
        let record = serde_json::json!({
            "version": 2, "saved_at_ms": saved_at_ms, "servers": ["tftp"], "file_server_user": user,
        });
        host.set_document("resume", &record.to_string());

        let service = Service::new(host.clone());
        service.resume_servers().await;

        assert!(running(&service).await.is_empty(), "{record}");
    }
}
