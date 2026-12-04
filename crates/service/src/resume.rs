//! Servers that come back after the service restarts for an update.
//!
//! Before the setup program stops the service to replace it, it asks the
//! service to remember which servers are running (the `resume` document).
//! The new service starts them again from their own saved settings, with
//! the same checks as a start from a widget (the DHCP Server still looks
//! for a Foreign DHCP server first). A record older than [`FRESH_FOR`] is
//! ignored, so a service stopped and started later by hand, or a PC
//! restarted the next day, starts no server by itself. The record is used
//! once.

use std::time::{Duration, UNIX_EPOCH};

use matools_protocol::service::Server;
use matools_protocol::speed::ServerStartRequest;
use matools_protocol::{neighbors, syslog};
use serde::{Deserialize, Serialize};

use crate::Service;
use crate::tools;

const DOCUMENT: &str = "resume";
/// How long after being remembered the servers still come back.
const FRESH_FOR: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Default, Serialize, Deserialize)]
struct Record {
    version: u32,
    /// When it was remembered, in milliseconds since 1970.
    saved_at_ms: u64,
    servers: Vec<Server>,
}

/// Remembers the servers running now, for the next start of the service.
pub(crate) fn remember(service: &Service) -> Vec<Server> {
    let servers = service.servers.running();
    save(
        service,
        &Record {
            version: 1,
            saved_at_ms: now_ms(service),
            servers: servers.clone(),
        },
    );
    tracing::info!(?servers, "remembered the running servers for the restart");
    servers
}

/// Starts the remembered servers again, if they were remembered recently.
pub(crate) async fn resume(service: &Service) {
    let Some(record) = service
        .host()
        .load(DOCUMENT)
        .ok()
        .flatten()
        .and_then(|document| serde_json::from_str::<Record>(&document).ok())
    else {
        return;
    };
    if record.servers.is_empty() {
        return;
    }
    // Used once, whatever happens next.
    save(service, &Record::default());
    let age = now_ms(service).saturating_sub(record.saved_at_ms);
    if age > FRESH_FOR.as_millis() as u64 {
        tracing::info!(?record.servers, age_ms = age, "remembered servers are too old to start again");
        return;
    }
    for server in record.servers {
        match start(service, server).await {
            Ok(()) => tracing::info!(?server, "started again after the restart"),
            Err(error) => {
                tracing::warn!(?server, code = %error.code, detail = %error.detail, "could not start again after the restart");
            }
        }
    }
}

async fn start(service: &Service, server: Server) -> Result<(), matools_protocol::ErrorReply> {
    let missing = || matools_protocol::ErrorReply {
        code: "no_saved_settings".into(),
        detail: format!("{server:?} has no saved settings"),
    };
    match server {
        Server::Dhcp => tools::dhcp::start(service, true).await.map(drop),
        Server::Tftp => tools::tftp::start(service).await.map(drop),
        Server::Syslog => {
            let adapter_id = tools::syslog::state(service)
                .adapter_id
                .ok_or_else(missing)?;
            tools::syslog::start(service, syslog::StartRequest { adapter_id })
                .await
                .map(drop)
        }
        Server::Neighbors => {
            let adapter_id = tools::neighbors::state(service)
                .adapter_id
                .ok_or_else(missing)?;
            tools::neighbors::start(service, neighbors::StartRequest { adapter_id })
                .await
                .map(drop)
        }
        Server::Iperf => {
            let port = tools::speed::state(service).server.port;
            tools::speed::server_start(service, ServerStartRequest { port })
                .await
                .map(drop)
        }
    }
}

fn save(service: &Service, record: &Record) {
    let document = serde_json::to_string(record).expect("resume record serialises");
    if let Err(error) = service.host().save(DOCUMENT, &document) {
        tracing::warn!(%error, "could not save which servers to start again");
    }
}

fn now_ms(service: &Service) -> u64 {
    service
        .host()
        .now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}
