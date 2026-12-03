//! Tauri commands the widget screens call. Each one mirrors a method of the
//! `ServiceClient` interface in `app/src/lib/service/client.ts`, and its
//! return type matches the TypeScript type there.

use matools_client::{Client, ClientError};
use matools_protocol::{DEFAULT_ENDPOINT, Reply, Request};
use serde::Serialize;

/// Mirrors `ServiceStatus` in `app/src/lib/service/client.ts`.
#[derive(Debug, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ServiceStatus {
    Connected { version: String },
    NotRunning,
}

#[tauri::command]
pub async fn service_status() -> ServiceStatus {
    match ask_status().await {
        Ok(version) => ServiceStatus::Connected { version },
        Err(ClientError::NotRunning) => ServiceStatus::NotRunning,
        Err(error) => {
            tracing::warn!(%error, "could not get the service status");
            ServiceStatus::NotRunning
        }
    }
}

async fn ask_status() -> Result<String, ClientError> {
    let mut client = Client::connect(DEFAULT_ENDPOINT).await?;
    let Reply::ServiceStatus(status) = client.request(Request::ServiceStatus).await?;
    Ok(status.version)
}
