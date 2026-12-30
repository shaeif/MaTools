//! Passes every event from the MaTools Service on to the widgets, as the
//! Tauri event [`SERVICE_EVENT`] carrying the protocol's `Event` as is
//! (`{"event":"server.changed","data":{…}}`), and keeps the tray's list of
//! running servers. Reconnects whenever the service goes away and comes
//! back.

use std::time::Duration;

use matools_protocol::{Event, Reply, Request};
use tauri::{AppHandle, Emitter};

use crate::{engine, tray};

/// Read by `app/src/lib/service/tauri-client.ts`.
pub const SERVICE_EVENT: &str = "service-event";

/// How long to wait before trying the service again.
const RETRY: Duration = Duration::from_secs(2);

pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            if let Ok(mut client) = engine::connect().await {
                // The service sends some events only to accounts that may
                // change the PC, and knows the account once asked something.
                if client.request(Request::ServiceStatus).await.is_err() {
                    tokio::time::sleep(RETRY).await;
                    continue;
                }
                tracing::info!("listening for MaTools Service events");
                tray::set_running(&app, running_now().await);
                loop {
                    match client.next_event().await {
                        Ok(event) => {
                            if let Event::ServerChanged(change) = &event {
                                tray::server_changed(&app, change.server, change.running);
                            }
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
                tray::set_running(&app, []);
            }
            tokio::time::sleep(RETRY).await;
        }
    });
}

/// The servers running now, asked on a connection of its own.
async fn running_now() -> Vec<matools_protocol::service::Server> {
    let Ok(mut client) = engine::connect().await else {
        return Vec::new();
    };
    match client.request(Request::RunningServers).await {
        Ok(Reply::RunningServers(reply)) => reply.running,
        _ => Vec::new(),
    }
}
