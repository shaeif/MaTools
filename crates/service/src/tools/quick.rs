//! Quick Actions: one-click network fixes. Each runs on the PC and answers
//! once it is done; a fix that fails is an error naming what went wrong.

use std::io;

use matools_host::adapters::LinkStatus;
use matools_protocol::ErrorReply;
use matools_protocol::quick::{Fix, FixReply};

use crate::Service;

pub(crate) async fn fix(service: &Service, fix: Fix) -> Result<FixReply, ErrorReply> {
    let host = service.host_handle();
    let mut reply = FixReply {
        fix,
        adapters: Vec::new(),
        restart_needed: false,
    };
    match fix {
        Fix::FlushDns => blocking(move || host.flush_dns()).await,
        Fix::ClearArp => blocking(move || host.clear_arp_cache()).await,
        Fix::ResetNetwork => {
            reply.restart_needed = true;
            blocking(move || host.reset_network()).await
        }
        Fix::RenewDhcp => {
            reply.adapters = renew_all(service).await?;
            Ok(())
        }
    }
    .map_err(|error| {
        tracing::warn!(%error, ?fix, "network fix failed");
        ErrorReply {
            code: "fix_failed".into(),
            detail: error.to_string(),
        }
    })?;
    tracing::info!(?fix, "network fix done");
    Ok(reply)
}

/// Releases and renews the lease of every connected adapter that uses
/// DHCP, one after another; returns their names.
async fn renew_all(service: &Service) -> Result<Vec<String>, ErrorReply> {
    let host = service.host_handle();
    let adapters = blocking(move || host.adapters())
        .await
        .map_err(|error| ErrorReply {
            code: "fix_failed".into(),
            detail: error.to_string(),
        })?;
    let renewing: Vec<_> = adapters
        .into_iter()
        .filter(|a| a.dhcp && a.status == LinkStatus::Up)
        .collect();
    if renewing.is_empty() {
        return Err(ErrorReply {
            code: "no_dhcp_adapter".into(),
            detail: "no connected adapter gets its address from DHCP".into(),
        });
    }
    let mut renewed = Vec::new();
    let mut failures = Vec::new();
    let ids: Vec<String> = renewing.iter().map(|a| a.id.clone()).collect();
    let host = service.host_handle();
    let results = blocking(move || Ok(host.new_leases(&ids)))
        .await
        .map_err(|error| ErrorReply {
            code: "fix_failed".into(),
            detail: error.to_string(),
        })?;
    for (adapter, result) in renewing.into_iter().zip(results) {
        match result {
            Ok(()) => renewed.push(adapter.name),
            Err(error) => failures.push(format!("{}: {error}", adapter.name)),
        }
    }
    let _ = super::ip_config::announce_now(service).await;
    if renewed.is_empty()
        && failures
            .iter()
            .all(|f| f.contains(matools_host::elevation::DECLINED))
    {
        return Err(ErrorReply {
            code: "permission_declined".into(),
            detail: failures.join("; "),
        });
    }
    if !failures.is_empty() {
        return Err(ErrorReply {
            code: "renew_failed".into(),
            detail: failures.join("; "),
        });
    }
    Ok(renewed)
}

async fn blocking<T: Send + 'static>(
    call: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    tokio::task::spawn_blocking(call)
        .await
        .unwrap_or_else(|error| Err(io::Error::other(error)))
}
