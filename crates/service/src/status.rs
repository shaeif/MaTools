//! `service.status`: is the service there, which version is it, and what
//! may the asking account have it change.

use matools_protocol::PROTOCOL_VERSION;
use matools_protocol::service::StatusReply;

use crate::{Caller, Service};

pub(crate) fn status(service: &Service, caller: &Caller) -> StatusReply {
    let uptime = service
        .host()
        .now()
        .duration_since(service.started_at)
        .unwrap_or_default();
    StatusReply {
        version: env!("CARGO_PKG_VERSION").to_string(),
        protocol_version: PROTOCOL_VERSION,
        uptime_seconds: uptime.as_secs(),
        permission: caller.permission(service),
        in_app: service.host().asks_permission(),
    }
}
