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
    let service = Service::new(Arc::new(FakeHost::new()));
    let (stop_tx, stop_rx) = oneshot::channel();
    let listener = transport::Listener::bind(endpoint).expect("bind endpoint");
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
