//! DNS Lookup: one name, one record type, several servers at once.
//! Mirrored by `app/src/widgets/dns/dns.ts`.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum RecordType {
    A,
    Aaaa,
    Mx,
    Txt,
    Cname,
    Ns,
    Ptr,
    Soa,
}

/// The most servers asked at once.
pub const MAX_SERVERS: usize = 8;
/// How long each server has to answer.
pub const TIMEOUT_MS: u64 = 3000;

/// The request to look a name up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LookupRequest {
    /// A host name, or an IP address for PTR.
    pub name: String,
    pub record_type: RecordType,
    /// Ask the DNS server Windows uses too, first.
    pub system: bool,
    /// Other servers to ask, in order.
    pub servers: Vec<IpAddr>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LookupStatus {
    /// Records came back.
    Answer,
    /// The name exists but has no records of this type.
    NoRecords,
    /// NXDOMAIN.
    NoSuchName,
    ServerFailure,
    Refused,
    /// Nothing came back in time.
    NoAnswer,
    /// Something else went wrong: see `detail`.
    Failed,
}

/// One record in an answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DnsRecord {
    /// `A`, `CNAME`, ...: on the way to the type asked for, a CNAME may
    /// come first.
    pub record_type: String,
    /// The address, name or text; `10 mail.example.com` for MX.
    pub value: String,
    pub ttl: u32,
}

/// How one server answered.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServerAnswer {
    /// `None` if Windows uses no DNS server (for the system entry).
    pub server: Option<IpAddr>,
    /// The DNS server Windows uses.
    pub system: bool,
    pub status: LookupStatus,
    pub records: Vec<DnsRecord>,
    /// How long the answer took.
    pub time_ms: Option<f64>,
    pub detail: Option<String>,
}

/// Reply to `dns.lookup`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LookupReply {
    /// The name asked about: for PTR, the reverse name of the address.
    pub query: String,
    pub record_type: RecordType,
    /// In the order asked: the system server first.
    pub answers: Vec<ServerAnswer>,
}
