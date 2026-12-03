//! Tauri commands about the MaTools Service. Each one mirrors a method of
//! the `ServiceClient` interface in `app/src/lib/service/client.ts`, and its
//! return type matches the TypeScript type there. The widget window commands
//! are in [`crate::widgets`].

use matools_client::{Client, ClientError};
use matools_protocol::service::{Server, StatusReply};
use matools_protocol::{DEFAULT_ENDPOINT, ErrorReply, PROTOCOL_VERSION, Reply, Request};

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

/// Sends one request to the MaTools Service and returns its reply's data.
/// Behind `ServiceClient.request` in the widgets, so a new service request
/// needs no command of its own. Fails with the service's `{code, detail}`,
/// or `not_running` / `failed` when it could not be asked.
#[tauri::command]
pub async fn service_request(request: Request) -> Result<serde_json::Value, ErrorReply> {
    let mut client = Client::connect(DEFAULT_ENDPOINT)
        .await
        .map_err(request_failed)?;
    let reply = client.request(request).await.map_err(request_failed)?;
    Ok(reply_data(&reply))
}

/// The `data` of a reply as the service sends it (`{"reply": …, "data": …}`).
fn reply_data(reply: &Reply) -> serde_json::Value {
    match serde_json::to_value(reply) {
        Ok(serde_json::Value::Object(mut fields)) => {
            fields.remove("data").unwrap_or(serde_json::Value::Null)
        }
        _ => serde_json::Value::Null,
    }
}

fn request_failed(error: ClientError) -> ErrorReply {
    match error {
        ClientError::Refused(reply) => reply,
        ClientError::NotRunning => ErrorReply {
            code: "not_running".into(),
            detail: error.to_string(),
        },
        other => {
            tracing::warn!(error = %other, "a request to the MaTools Service failed");
            ErrorReply {
                code: "failed".into(),
                detail: other.to_string(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use matools_protocol::service::RunningServersReply;

    #[test]
    fn hands_the_widget_only_the_reply_data() {
        let reply = Reply::RunningServers(RunningServersReply {
            running: vec![Server::Tftp],
        });

        assert_eq!(
            reply_data(&reply),
            serde_json::json!({ "running": ["tftp"] })
        );
    }

    #[test]
    fn widgets_send_requests_as_method_and_params() {
        let request: Request =
            serde_json::from_value(serde_json::json!({ "method": "ip_config.adapters" })).unwrap();

        assert_eq!(request, Request::IpConfigAdapters);
    }
}
