//! `service.status`: is the service there, and which version is it.

use matools_protocol::PROTOCOL_VERSION;
use matools_protocol::service::StatusReply;

use crate::Service;

pub(crate) fn status(service: &Service) -> StatusReply {
    let uptime = service
        .host()
        .now()
        .duration_since(service.started_at)
        .unwrap_or_default();
    StatusReply {
        version: env!("CARGO_PKG_VERSION").to_string(),
        protocol_version: PROTOCOL_VERSION,
        uptime_seconds: uptime.as_secs(),
    }
}
