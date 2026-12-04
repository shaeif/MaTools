//! Seam 1: which servers the service is running, asked through the request
//! interface. Each server's own tests cover it starting and stopping.

use std::sync::Arc;

use matools_host::fake::FakeHost;
use matools_protocol::service::RunningServersReply;
use matools_protocol::{Reply, Request};
use matools_service::Service;

#[tokio::test]
async fn a_new_service_runs_no_servers() {
    let service = Service::new(Arc::new(FakeHost::new()));

    let reply = service.handle(Request::RunningServers).await;

    assert_eq!(
        reply,
        Ok(Reply::RunningServers(RunningServersReply {
            running: vec![]
        }))
    );
}
