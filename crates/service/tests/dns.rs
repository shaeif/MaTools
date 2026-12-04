//! Seam 1: DNS Lookup through the service request interface, against
//! scripted DNS servers on the fake host.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use matools_host::adapters::{Adapter, LinkStatus};
use matools_host::fake::FakeHost;
use matools_host::probes::UdpAnswer;
use matools_protocol::dns::{
    DnsRecord, LookupReply, LookupRequest, LookupStatus, RecordType, ServerAnswer,
};
use matools_protocol::{ErrorReply, Reply, Request};
use matools_service::Service;

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

/// The name a query asks about, read from its question.
fn question(query: &[u8]) -> String {
    let mut labels = Vec::new();
    let mut at = 12;
    while query[at] != 0 {
        let length = usize::from(query[at]);
        labels.push(String::from_utf8_lossy(&query[at + 1..at + 1 + length]).into_owned());
        at += 1 + length;
    }
    labels.join(".")
}

/// The reply to `query`: its id and question, `rcode`, and these answers
/// (type code, data).
fn reply(query: &[u8], rcode: u8, answers: &[(u16, Vec<u8>)]) -> UdpAnswer {
    let question_end = query.len() - 11; // before the EDNS OPT record
    let mut message = query[..question_end].to_vec();
    message[2] = 0x81;
    message[3] = 0x80 | rcode;
    message[6..8].copy_from_slice(&(answers.len() as u16).to_be_bytes());
    message[10..12].copy_from_slice(&[0, 0]);
    for (kind, data) in answers {
        message.extend_from_slice(&[0xC0, 12]);
        message.extend_from_slice(&kind.to_be_bytes());
        message.extend_from_slice(&[0, 1, 0, 0, 1, 44]); // class IN, TTL 300
        message.extend_from_slice(&(data.len() as u16).to_be_bytes());
        message.extend_from_slice(data);
    }
    UdpAnswer::Reply(message)
}

/// A DNS server that knows these names' IPv4 addresses.
fn server(host: &FakeHost, address: &str, names: &'static [(&'static str, [u8; 4])]) {
    host.set_udp_server(SocketAddr::new(ip(address), 53), move |query| {
        let asked = question(query);
        match names.iter().find(|(name, _)| *name == asked) {
            Some((_, v4)) => reply(query, 0, &[(1, v4.to_vec())]),
            None => reply(query, 3, &[]),
        }
    });
}

fn adapter(dns: &[Ipv4Addr]) -> Adapter {
    Adapter {
        id: "{E}".into(),
        name: "Ethernet".into(),
        description: "Intel".into(),
        status: LinkStatus::Up,
        speed_bps: None,
        mac: None,
        dhcp: true,
        addresses: Vec::new(),
        gateway: Some(Ipv4Addr::new(192, 168, 50, 1)),
        dns: dns.to_vec(),
        dns_automatic: true,
    }
}

fn request(name: &str, record_type: RecordType, system: bool, servers: &[&str]) -> Request {
    Request::DnsLookup(LookupRequest {
        name: name.into(),
        record_type,
        system,
        servers: servers.iter().map(|s| ip(s)).collect(),
    })
}

async fn lookup(service: &Service, request: Request) -> Result<LookupReply, ErrorReply> {
    match service.handle(request).await? {
        Reply::DnsLookup(reply) => Ok(reply),
        other => panic!("expected the lookup, got {other:?}"),
    }
}

fn a_record(value: &str) -> DnsRecord {
    DnsRecord {
        record_type: "A".into(),
        value: value.into(),
        ttl: 300,
    }
}

#[tokio::test(start_paused = true)]
async fn every_server_is_asked_and_answers_in_the_order_asked() {
    let host = Arc::new(FakeHost::new());
    host.set_adapters(vec![adapter(&[Ipv4Addr::new(192, 168, 50, 1)])]);
    server(
        &host,
        "192.168.50.1",
        &[("intranet.lab.local", [192, 168, 50, 20])],
    );
    server(&host, "1.1.1.1", &[]);
    server(&host, "8.8.8.8", &[]);
    let service = Service::new(host);

    let reply = lookup(
        &service,
        request(
            "intranet.lab.local",
            RecordType::A,
            true,
            &["1.1.1.1", "8.8.8.8"],
        ),
    )
    .await
    .unwrap();

    assert_eq!(reply.query, "intranet.lab.local");
    let summary: Vec<_> = reply
        .answers
        .iter()
        .map(|a| (a.server, a.system, a.status, a.records.clone()))
        .collect();
    assert_eq!(
        summary,
        [
            (
                Some(ip("192.168.50.1")),
                true,
                LookupStatus::Answer,
                vec![a_record("192.168.50.20")]
            ),
            (Some(ip("1.1.1.1")), false, LookupStatus::NoSuchName, vec![]),
            (Some(ip("8.8.8.8")), false, LookupStatus::NoSuchName, vec![]),
        ]
    );
    assert!(reply.answers.iter().all(|a| a.time_ms.is_some()));
}

#[tokio::test(start_paused = true)]
async fn servers_are_asked_at_the_same_time() {
    let host = Arc::new(FakeHost::new());
    host.set_probe_delay(Duration::from_secs(1));
    for address in ["1.1.1.1", "8.8.8.8", "9.9.9.9"] {
        server(&host, address, &[("example.com", [93, 184, 216, 34])]);
    }
    let service = Service::new(host);
    let started = tokio::time::Instant::now();

    let reply = lookup(
        &service,
        request(
            "example.com",
            RecordType::A,
            false,
            &["1.1.1.1", "8.8.8.8", "9.9.9.9"],
        ),
    )
    .await
    .unwrap();

    assert!(
        started.elapsed() < Duration::from_millis(1500),
        "{:?}",
        started.elapsed()
    );
    assert!(reply.answers.iter().all(|a| a.time_ms == Some(1000.0)));
}

#[tokio::test(start_paused = true)]
async fn a_ptr_lookup_asks_for_the_reverse_name_of_an_address() {
    let host = Arc::new(FakeHost::new());
    host.set_udp_server(SocketAddr::new(ip("1.1.1.1"), 53), |query| {
        assert_eq!(question(query), "20.50.168.192.in-addr.arpa");
        reply(query, 0, &[(12, b"\x08intranet\x03lab\x00".to_vec())])
    });
    let service = Service::new(host);

    let reply = lookup(
        &service,
        request("192.168.50.20", RecordType::Ptr, false, &["1.1.1.1"]),
    )
    .await
    .unwrap();

    assert_eq!(reply.query, "20.50.168.192.in-addr.arpa");
    assert_eq!(reply.answers[0].records[0].record_type, "PTR");
    assert_eq!(reply.answers[0].records[0].value, "intranet.lab");
}

#[tokio::test(start_paused = true)]
async fn silence_a_closed_port_and_a_reply_to_someone_else_are_told_apart() {
    let host = Arc::new(FakeHost::new());
    host.set_udp_port(SocketAddr::new(ip("10.0.0.2"), 53), UdpAnswer::Unreachable);
    host.set_udp_server(SocketAddr::new(ip("10.0.0.3"), 53), |query| {
        let mut wrong = query.to_vec();
        wrong[0] ^= 0xFF;
        reply(&wrong, 0, &[])
    });
    host.set_udp_server(SocketAddr::new(ip("10.0.0.4"), 53), |query| {
        reply(query, 0, &[])
    });
    let service = Service::new(host);

    let reply = lookup(
        &service,
        request(
            "example.com",
            RecordType::Mx,
            false,
            &["10.0.0.1", "10.0.0.2", "10.0.0.3", "10.0.0.4"],
        ),
    )
    .await
    .unwrap();

    let statuses: Vec<_> = reply.answers.iter().map(|a| a.status).collect();
    assert_eq!(
        statuses,
        [
            LookupStatus::NoAnswer,
            LookupStatus::Failed,
            LookupStatus::Failed,
            LookupStatus::NoRecords,
        ]
    );
    assert_eq!(
        reply.answers[2].detail.as_deref(),
        Some("the answer was not to this question")
    );
}

#[tokio::test(start_paused = true)]
async fn without_a_dns_server_on_the_pc_the_system_entry_says_so() {
    let host = Arc::new(FakeHost::new());
    host.set_adapters(vec![adapter(&[])]);
    let service = Service::new(host);

    let reply = lookup(&service, request("example.com", RecordType::A, true, &[]))
        .await
        .unwrap();

    assert_eq!(
        reply.answers,
        [ServerAnswer {
            server: None,
            system: true,
            status: LookupStatus::Failed,
            records: Vec::new(),
            time_ms: None,
            detail: Some("Windows uses no DNS server".into()),
        }]
    );
}

#[tokio::test(start_paused = true)]
async fn what_cannot_be_looked_up_is_refused() {
    let service = Service::new(Arc::new(FakeHost::new()));
    let nine: Vec<String> = (1..=9).map(|n| format!("10.0.0.{n}")).collect();
    let nine: Vec<&str> = nine.iter().map(String::as_str).collect();

    for (request, code) in [
        (request("", RecordType::A, true, &[]), "invalid_name"),
        (
            request("bad..name", RecordType::A, true, &[]),
            "invalid_name",
        ),
        (
            request("example.com", RecordType::A, false, &[]),
            "no_servers",
        ),
        (
            request("example.com", RecordType::A, false, &nine),
            "too_many_servers",
        ),
    ] {
        assert_eq!(lookup(&service, request).await.unwrap_err().code, code);
    }
}
