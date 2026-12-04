//! Passes every event from the MaTools Service on to the widgets, as the
//! Tauri event [`SERVICE_EVENT`] carrying the protocol's `Event` as is
//! (`{"event":"server.changed","data":{…}}`). Reconnects whenever the
//! service goes away and comes back.

use std::time::Duration;

use matools_client::Client;
use matools_protocol::DEFAULT_ENDPOINT;
use tauri::{AppHandle, Emitter};

/// Read by `app/src/lib/service/tauri-client.ts`.
pub const SERVICE_EVENT: &str = "service-event";

/// How long to wait before trying the service again.
const RETRY: Duration = Duration::from_secs(2);

pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            if let Ok(mut client) = Client::connect(DEFAULT_ENDPOINT).await {
                tracing::info!("listening for MaTools Service events");
                loop {
                    match client.next_event().await {
                        Ok(event) => {
                            if let Err(error) = app.emit(SERVICE_EVENT, &event) {
                                tracing::warn!(%error, "could not pass a service event on");
                            }
                        }
                        Err(error) => {
                            tracing::info!(%error, "stopped hearing MaTools Service events");
                            break;
                        }
                    }
                }
            }
            tokio::time::sleep(RETRY).await;
        }
    });
}
