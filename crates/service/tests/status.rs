//! Seam 1: the service request interface, in process, against the fake host.

use std::sync::Arc;
use std::time::Duration;

use matools_host::fake::FakeHost;
use matools_protocol::service::{Permission, StatusReply};
use matools_protocol::{PROTOCOL_VERSION, Reply, Request};
use matools_service::Service;

#[tokio::test]
async fn status_reports_the_service_version_and_protocol_version() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host);

    let reply = service.handle(Request::ServiceStatus).await;

    assert_eq!(
        reply,
        Ok(Reply::ServiceStatus(StatusReply {
            version: env!("CARGO_PKG_VERSION").to_string(),
            protocol_version: PROTOCOL_VERSION,
            uptime_seconds: 0,
            permission: Permission::Administrator,
            in_app: false,
        }))
    );
}

#[tokio::test]
async fn status_reports_uptime_from_the_host_clock() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());

    host.advance(Duration::from_secs(90));
    let reply = service.handle(Request::ServiceStatus).await;

    let Ok(Reply::ServiceStatus(status)) = reply else {
        panic!("expected a status reply, got {reply:?}");
    };
    assert_eq!(status.uptime_seconds, 90);
}
