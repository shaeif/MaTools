//! DNS Lookup: asks several DNS servers the same question at once, each
//! over UDP port 53, and reports every answer with its time.

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use matools_host::Host;
use matools_host::adapters::LinkStatus;
use matools_host::probes::UdpAnswer;
use matools_netlogic::dns::{self, Rcode};
use matools_protocol::ErrorReply;
use matools_protocol::dns::{
    DnsRecord, LookupReply, LookupRequest, LookupStatus, MAX_SERVERS, RecordType, ServerAnswer,
    TIMEOUT_MS,
};
use tokio::task::JoinSet;

use crate::Service;

const TIMEOUT: Duration = Duration::from_millis(TIMEOUT_MS);

pub(crate) async fn lookup(
    service: &Service,
    request: LookupRequest,
) -> Result<LookupReply, ErrorReply> {
    let typed = request.name.trim();
    let kind = record_type(request.record_type);
    let query = match typed.parse::<IpAddr>() {
        Ok(address) if kind == dns::RecordType::Ptr => dns::reverse_name(address),
        _ => typed.trim_end_matches('.').to_string(),
    };
    if dns::query(0, &query, kind).is_err() {
        return Err(refused(
            "invalid_name",
            &format!("{typed:?} is not a name that can be looked up"),
        ));
    }
    let mut servers = request.servers.clone();
    servers.dedup();
    if servers.len() > MAX_SERVERS {
        return Err(refused(
            "too_many_servers",
            &format!("ask at most {MAX_SERVERS} servers"),
        ));
    }
    if !request.system && servers.is_empty() {
        return Err(refused("no_servers", "choose a server to ask"));
    }

    let host = service.host_handle();
    let mut asking: Vec<(Option<IpAddr>, bool)> = Vec::new();
    if request.system {
        asking.push((system_server(&host).await, true));
    }
    asking.extend(servers.into_iter().map(|s| (Some(s), false)));

    let mut tasks = JoinSet::new();
    for (index, (server, system)) in asking.into_iter().enumerate() {
        let host = host.clone();
        let query = query.clone();
        tasks.spawn(async move {
            let answer = match server {
                Some(address) => ask(host, address, &query, kind).await,
                None => Asked {
                    status: LookupStatus::Failed,
                    detail: Some("Windows uses no DNS server".into()),
                    ..Asked::default()
                },
            };
            (
                index,
                ServerAnswer {
                    server,
                    system,
                    status: answer.status,
                    records: answer.records,
                    time_ms: answer.time_ms,
                    detail: answer.detail,
                },
            )
        });
    }
    let mut answers: Vec<(usize, ServerAnswer)> = tasks.join_all().await;
    answers.sort_by_key(|(index, _)| *index);
    tracing::info!(%query, kind = kind.name(), "looked up");
    Ok(LookupReply {
        query,
        record_type: request.record_type,
        answers: answers.into_iter().map(|(_, a)| a).collect(),
    })
}

/// How one server answered.
pub(crate) struct Asked {
    pub(crate) status: LookupStatus,
    pub(crate) records: Vec<DnsRecord>,
    time_ms: Option<f64>,
    detail: Option<String>,
}

impl Default for Asked {
    /// Nothing came back in time.
    fn default() -> Self {
        Asked {
            status: LookupStatus::NoAnswer,
            records: Vec::new(),
            time_ms: None,
            detail: None,
        }
    }
}

/// Asks one server, waiting at most [`TIMEOUT`].
pub(crate) async fn ask(
    host: Arc<dyn Host>,
    server: IpAddr,
    query: &str,
    kind: dns::RecordType,
) -> Asked {
    let id = (RandomState::new().hash_one(server) & 0xFFFF) as u16;
    let Ok(payload) = dns::query(id, query, kind) else {
        return failed("the name cannot be asked");
    };
    let started = tokio::time::Instant::now();
    let answer = tokio::time::timeout(
        TIMEOUT,
        host.probe_udp(SocketAddr::new(server, 53), &payload, TIMEOUT),
    )
    .await;
    let time_ms = Some((started.elapsed().as_secs_f64() * 10_000.0).round() / 10.0);
    let bytes = match answer {
        Ok(Ok(UdpAnswer::Reply(bytes))) => bytes,
        Ok(Ok(UdpAnswer::Unreachable)) => return failed("no DNS server answers there"),
        Ok(Ok(UdpAnswer::NoAnswer)) | Err(_) => return Asked::default(),
        Ok(Err(error)) => return failed(&error.to_string()),
    };
    let response = match dns::parse_response(&bytes, id) {
        Ok(response) => response,
        Err(error) => return failed(&error.to_string()),
    };
    let (status, detail) = match response.rcode {
        Rcode::NoError if response.answers.is_empty() => (LookupStatus::NoRecords, None),
        Rcode::NoError => (LookupStatus::Answer, None),
        Rcode::NoSuchName => (LookupStatus::NoSuchName, None),
        Rcode::ServerFailure => (LookupStatus::ServerFailure, None),
        Rcode::Refused => (LookupStatus::Refused, None),
        other => (
            LookupStatus::Failed,
            Some(format!("the server answered {other:?}")),
        ),
    };
    Asked {
        status,
        records: response
            .answers
            .into_iter()
            .map(|record| DnsRecord {
                record_type: record.record_type.map_or("?", |t| t.name()).to_string(),
                value: record.value,
                ttl: record.ttl,
            })
            .collect(),
        time_ms,
        detail,
    }
}

/// The DNS server Windows uses: the first one of a connected adapter,
/// preferring one with a gateway (the way out).
async fn system_server(host: &Arc<dyn Host>) -> Option<IpAddr> {
    let host = host.clone();
    let adapters = tokio::task::spawn_blocking(move || host.adapters())
        .await
        .ok()?
        .ok()?;
    let mut connected: Vec<_> = adapters
        .into_iter()
        .filter(|a| a.status == LinkStatus::Up && !a.dns.is_empty())
        .collect();
    connected.sort_by_key(|a| a.gateway.is_none());
    connected.first().map(|a| IpAddr::V4(a.dns[0]))
}

fn record_type(kind: RecordType) -> dns::RecordType {
    match kind {
        RecordType::A => dns::RecordType::A,
        RecordType::Aaaa => dns::RecordType::Aaaa,
        RecordType::Mx => dns::RecordType::Mx,
        RecordType::Txt => dns::RecordType::Txt,
        RecordType::Cname => dns::RecordType::Cname,
        RecordType::Ns => dns::RecordType::Ns,
        RecordType::Ptr => dns::RecordType::Ptr,
        RecordType::Soa => dns::RecordType::Soa,
    }
}

fn failed(detail: &str) -> Asked {
    Asked {
        status: LookupStatus::Failed,
        detail: Some(detail.into()),
        ..Asked::default()
    }
}

fn refused(code: &str, detail: &str) -> ErrorReply {
    ErrorReply {
        code: code.into(),
        detail: detail.into(),
    }
}
