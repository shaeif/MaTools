//! Servers that come back after the service restarts for an update.
//!
//! Before the setup program stops the service to replace it, it asks the
//! service to remember which servers are running (the `resume` document).
//! The new service starts them again from their own saved settings, with
//! the same checks as a start from a widget (the DHCP Server still looks
//! for a Foreign DHCP server first). A record older than [`FRESH_FOR`] is
//! ignored, so a service stopped and started later by hand, or a PC
//! restarted the next day, starts no server by itself. The record is used
//! once. A Packet Capture isn't started again: it would be another file,
//! with a gap nobody asked for.
//!
//! The File Server and Syslog work with files as the user of the app that
//! started them ([`crate::Caller`]). They come back as that user, if they
//! are signed in at the PC's screen; otherwise the File Server stays off and
//! Syslog doesn't save. A record from before users were remembered
//! (version 1) starts neither with files.

use std::time::{Duration, UNIX_EPOCH};

use matools_protocol::service::Server;
use matools_protocol::speed::ServerStartRequest;
use matools_protocol::{neighbors, syslog};
use serde::{Deserialize, Serialize};

use crate::tools;
use crate::{Caller, Service};

const DOCUMENT: &str = "resume";
/// How long after being remembered the servers still come back.
const FRESH_FOR: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Default, Serialize, Deserialize)]
struct Record {
    version: u32,
    /// When it was remembered, in milliseconds since 1970.
    saved_at_ms: u64,
    servers: Vec<Server>,
    /// The SID of the user the File Server worked as. None: it stays off.
    #[serde(default)]
    file_server_user: Option<String>,
    /// The SID of the user Syslog saved as. None: it doesn't save.
    #[serde(default)]
    syslog_user: Option<String>,
}

/// Records with users.
const VERSION: u32 = 2;

/// Remembers the servers running now, for the next start of the service.
pub(crate) fn remember(service: &Service) -> Vec<Server> {
    let mut servers = service.servers.running();
    servers.retain(|server| *server != Server::Capture);
    save(
        service,
        &Record {
            version: VERSION,
            saved_at_ms: now_ms(service),
            servers: servers.clone(),
            file_server_user: tools::tftp::serving_as(service),
            syslog_user: tools::syslog::saving_as(service),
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
    // One from the future is no record of ours.
    let age = now_ms(service).checked_sub(record.saved_at_ms);
    if age.is_none_or(|age| age > FRESH_FOR.as_millis() as u64) {
        tracing::info!(?record.servers, age_ms = ?age, "remembered servers are too old to start again");
        return;
    }
    for &server in &record.servers {
        match start(service, server, &record).await {
            Ok(()) => tracing::info!(?server, "started again after the restart"),
            Err(error) => {
                tracing::warn!(?server, code = %error.code, detail = %error.detail, "could not start again after the restart");
            }
        }
    }
}

/// Whom to act as for a server that worked as user `sid`: them if signed
/// in, else nobody.
fn caller_for(service: &Service, record: &Record, sid: Option<&String>) -> Caller {
    if record.version < VERSION {
        return Caller::Unknown;
    }
    match sid {
        // Never with the service's own rights.
        None => Caller::Unknown,
        Some(sid) => match service.host().signed_in_user(sid) {
            Some(user) => Caller::User(user),
            None => {
                tracing::warn!(%sid, "the user a server worked as isn't signed in");
                Caller::Unknown
            }
        },
    }
}

async fn start(
    service: &Service,
    server: Server,
    record: &Record,
) -> Result<(), matools_protocol::ErrorReply> {
    let missing = || matools_protocol::ErrorReply {
        code: "no_saved_settings".into(),
        detail: format!("{server:?} has no saved settings"),
    };
    match server {
        Server::Dhcp => tools::dhcp::start(service, true).await.map(drop),
        Server::Tftp => {
            let caller = caller_for(service, record, record.file_server_user.as_ref());
            tools::tftp::start(service, &caller).await.map(drop)
        }
        Server::Syslog => {
            let adapter_id = tools::syslog::state(service)
                .adapter_id
                .ok_or_else(missing)?;
            let caller = caller_for(service, record, record.syslog_user.as_ref());
            tools::syslog::start(service, &caller, syslog::StartRequest { adapter_id })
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
        // Never remembered.
        Server::Capture => Ok(()),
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
