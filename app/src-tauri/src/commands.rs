//! Tauri commands about the MaTools Service. Each one mirrors a method of
//! the `ServiceClient` interface in `app/src/lib/service/client.ts`, and its
//! return type matches the TypeScript type there. The widget window commands
//! are in [`crate::widgets`].

use matools_client::{Client, ClientError};
use matools_protocol::service::{Server, StatusReply};
use matools_protocol::{DEFAULT_ENDPOINT, PROTOCOL_VERSION, Reply, Request};

use crate::status::{self, ServiceStatus};

#[tauri::command]
pub async fn service_status() -> ServiceStatus {
    match ask_status().await {
        Ok(reply) => status::from_reply(reply, env!("CARGO_PKG_VERSION"), PROTOCOL_VERSION),
        Err(ClientError::NotRunning) => ServiceStatus::NotRunning,
        Err(error) => {
            tracing::warn!(%error, "could not get the service status");
            ServiceStatus::NotRunning
        }
    }
}

async fn ask_status() -> Result<StatusReply, ClientError> {
    let mut client = Client::connect(DEFAULT_ENDPOINT).await?;
    match client.request(Request::ServiceStatus).await? {
        Reply::ServiceStatus(status) => Ok(status),
        other => Err(ClientError::UnexpectedReply(Box::new(other))),
    }
}

/// The servers running in the MaTools Service; none if it is not running.
#[tauri::command]
pub async fn running_servers() -> Vec<Server> {
    let ask = async {
        let mut client = Client::connect(DEFAULT_ENDPOINT).await?;
        match client.request(Request::RunningServers).await? {
            Reply::RunningServers(reply) => Ok(reply.running),
            other => Err(ClientError::UnexpectedReply(Box::new(other))),
        }
    };
    match ask.await {
        Ok(running) => running,
        Err(ClientError::NotRunning) => Vec::new(),
        Err(error) => {
            tracing::warn!(%error, "could not ask which servers are running");
            Vec::new()
        }
    }
}

/// Asks Windows to start the MaTools Service. `false` if it could not.
#[tauri::command]
pub async fn start_service() -> bool {
    let started = tauri::async_runtime::spawn_blocking(matools_desktop::start_service).await;
    match started {
        Ok(Ok(())) => true,
        Ok(Err(error)) => {
            tracing::warn!(%error, "could not start the MaTools Service");
            false
        }
        Err(error) => {
            tracing::warn!(%error, "starting the MaTools Service did not finish");
            false
        }
    }
}
