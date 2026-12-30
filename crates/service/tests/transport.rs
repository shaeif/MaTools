//! Seam 1 over the real local transport (Unix socket here, named pipe on
//! Windows): what the desktop app sees when it connects.

use std::sync::Arc;
use std::time::Duration;

use matools_client::{Client, ClientError};
use matools_host::fake::FakeHost;
use matools_protocol::{Event, Reply, Request};
use matools_service::{Service, transport};
use tokio::sync::oneshot;

/// A fresh endpoint per test so tests can run side by side.
fn unique_endpoint(name: &str) -> String {
    let id = format!("matools-test-{}-{name}", std::process::id());
    if cfg!(windows) {
        format!(r"\\.\pipe\{id}")
    } else {
        std::env::temp_dir()
            .join(format!("{id}.sock"))
            .to_string_lossy()
            .into_owned()
    }
}

/// Starts the service on `endpoint`; send on the returned channel to stop it.
async fn start_service(endpoint: &str) -> (oneshot::Sender<()>, tokio::task::JoinHandle<()>) {
    start_service_on(
        endpoint,
        Arc::new(FakeHost::new()),
        transport::Listener::bind(endpoint).expect("bind endpoint"),
    )
}

fn start_service_on(
    _endpoint: &str,
    host: Arc<FakeHost>,
    listener: transport::Listener,
) -> (oneshot::Sender<()>, tokio::task::JoinHandle<()>) {
    let service = Service::new(host);
    let (stop_tx, stop_rx) = oneshot::channel();
    let task = tokio::spawn(async move {
        transport::serve(service, listener, async {
            let _ = stop_rx.await;
        })
        .await
        .expect("serve");
    });
    (stop_tx, task)
}

#[tokio::test]
async fn app_gets_the_service_status_over_the_local_endpoint() {
    let endpoint = unique_endpoint("status");
    let (_stop, _task) = start_service(&endpoint).await;

    let mut client = Client::connect(&endpoint).await.expect("connect");
    let reply = client.request(Request::ServiceStatus).await.expect("reply");

    let Reply::ServiceStatus(status) = reply else {
        panic!("expected a status reply, got {reply:?}");
    };
    assert_eq!(status.version, env!("CARGO_PKG_VERSION"));
}

#[tokio::test]
async fn connecting_when_the_service_is_not_running_says_so() {
    let endpoint = unique_endpoint("absent");

    let result = Client::connect(&endpoint).await;

    assert!(
        matches!(result, Err(ClientError::NotRunning)),
        "got {:?}",
        result.err()
    );
}

#[tokio::test]
async fn connected_apps_are_told_when_the_service_stops() {
    let endpoint = unique_endpoint("stopping");
    let (stop, task) = start_service(&endpoint).await;
    let mut client = Client::connect(&endpoint).await.expect("connect");
    // A round trip makes sure the connection is being served before we stop.
    client.request(Request::ServiceStatus).await.expect("reply");

    stop.send(()).unwrap();
    let event = tokio::time::timeout(Duration::from_secs(5), client.next_event())
        .await
        .expect("event in time");

    assert_eq!(event.expect("event"), Event::ServiceStopping);
    task.await.unwrap();
}

/// The SID of the user running the tests, from `whoami`.
#[cfg(windows)]
fn my_sid() -> String {
    let output = std::process::Command::new("whoami")
        .args(["/user", "/fo", "csv", "/nh"])
        .output()
        .expect("whoami");
    let text = String::from_utf8_lossy(&output.stdout);
    text.trim()
        .rsplit(',')
        .next()
        .expect("a SID")
        .trim_matches('"')
        .to_string()
}

#[cfg(windows)]
#[tokio::test]
async fn requests_run_with_the_rights_of_the_apps_windows_user() {
    use matools_host::adapters::{Adapter, Ipv4Interface, LinkStatus};
    use matools_protocol::tftp::{FileProtocol, TftpSettings};

    let endpoint = unique_endpoint("as-user");
    let host = Arc::new(FakeHost::new());
    host.set_adapters(vec![Adapter {
        id: "{L}".into(),
        name: "Lab".into(),
        description: String::new(),
        status: LinkStatus::Up,
        speed_bps: None,
        mac: None,
        dhcp: false,
        addresses: vec![Ipv4Interface {
            address: std::net::Ipv4Addr::new(10, 0, 50, 1),
            prefix: 24,
        }],
        gateway: None,
        dns: vec![],
        dns_automatic: false,
    }]);
    host.add_folder(r"D:\Firmware");
    host.set_folder_off_limits(&my_sid(), r"D:\Firmware");
    let listener = transport::Listener::bind(&endpoint).expect("bind endpoint");
    let (_stop, _task) = start_service_on(&endpoint, host, listener);
    let mut client = Client::connect(&endpoint).await.expect("connect");
    client
        .request(Request::TftpSaveSettings(TftpSettings {
            adapter_id: "{L}".into(),
            root: r"D:\Firmware".into(),
            allow_uploads: false,
            allow_overwrite: false,
            protocol: FileProtocol::Tftp,
            user_name: String::new(),
            password: String::new(),
        }))
        .await
        .expect("saved");

    let started = client.request(Request::TftpStart).await;

    match started {
        Err(ClientError::Refused(error)) => assert_eq!(error.code, "root_denied"),
        other => panic!("expected root_denied, got {other:?}"),
    }
}

#[cfg(windows)]
#[tokio::test]
async fn a_service_for_other_programs_disconnects_this_one() {
    let endpoint = unique_endpoint("only-apps");
    let listener = transport::Listener::bind(&endpoint)
        .expect("bind endpoint")
        .only_apps(vec![std::path::PathBuf::from(
            r"C:\Program Files\MaTools\matools.exe",
        )]);
    let (_stop, _task) = start_service_on(&endpoint, Arc::new(FakeHost::new()), listener);

    let answered = match Client::connect(&endpoint).await {
        Ok(mut client) => tokio::time::timeout(
            Duration::from_secs(5),
            client.request(Request::ServiceStatus),
        )
        .await
        .expect("an answer or a closed pipe in time")
        .is_ok(),
        Err(_) => false,
    };

    assert!(!answered);
}

#[cfg(windows)]
#[tokio::test]
async fn a_service_for_this_program_answers_it() {
    let endpoint = unique_endpoint("this-app");
    let listener = transport::Listener::bind(&endpoint)
        .expect("bind endpoint")
        .only_apps(vec![std::env::current_exe().unwrap()]);
    let (_stop, _task) = start_service_on(&endpoint, Arc::new(FakeHost::new()), listener);

    let mut client = Client::connect(&endpoint).await.expect("connect");

    assert!(client.request(Request::ServiceStatus).await.is_ok());
}

#[cfg(windows)]
#[tokio::test]
async fn a_signed_in_user_cannot_add_an_instance_of_the_pipe() {
    // What the service grants signed-in users must not hold 0x4, the right
    // to create instances. The owner, here this same user, has it.
    let endpoint = unique_endpoint("instances");
    let _listener = transport::Listener::bind(&endpoint).expect("bind endpoint");
    let source = include_str!("../src/transport.rs");
    let granted = source
        .split("(A;;0x")
        .nth(1)
        .and_then(|rest| rest.split_once(";;;AU)"))
        .map(|(mask, _)| u32::from_str_radix(mask, 16).unwrap())
        .expect("the access of Authenticated Users");

    assert_eq!(granted & 0x4, 0);
    assert!(Client::connect(&endpoint).await.is_ok());
}

#[tokio::test]
async fn events_with_secrets_go_only_to_accounts_that_may_change_the_pc() {
    let host = Arc::new(FakeHost::new());
    let endpoint = unique_endpoint("secrets");
    #[cfg(windows)]
    host.set_rights(&my_sid(), matools_host::Rights::ReadOnly);
    let listener = transport::Listener::bind(&endpoint).expect("bind endpoint");
    let service = Service::new(host.clone());
    let serving = service.clone();
    tokio::spawn(transport::serve(serving, listener, std::future::pending()));
    let mut client = Client::connect(&endpoint).await.expect("connect");
    client.request(Request::ServiceStatus).await.expect("reply");

    service
        .handle(Request::TftpSaveSettings(
            matools_protocol::tftp::TftpSettings {
                adapter_id: "{L}".into(),
                root: r"D:\Firmware".into(),
                allow_uploads: false,
                allow_overwrite: false,
                protocol: matools_protocol::tftp::FileProtocol::Http,
                user_name: "tech".into(),
                password: "secret".into(),
            },
        ))
        .await
        .unwrap();
    let event = tokio::time::timeout(Duration::from_secs(5), client.next_event())
        .await
        .expect("event in time")
        .expect("event");

    let Event::TftpChanged(state) = event else {
        panic!("expected the File Server's state, got {event:?}");
    };
    let expected = if cfg!(windows) { "" } else { "secret" };
    assert_eq!(state.settings.unwrap().password, expected);
}
