//! DNS messages (RFC 1035): building a query for one name and record type,
//! and reading the answers a server sends back.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// The record types DNS Lookup asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordType {
    A,
    Ns,
    Cname,
    Soa,
    Ptr,
    Mx,
    Txt,
    Aaaa,
}

impl RecordType {
    pub fn code(self) -> u16 {
        match self {
            RecordType::A => 1,
            RecordType::Ns => 2,
            RecordType::Cname => 5,
            RecordType::Soa => 6,
            RecordType::Ptr => 12,
            RecordType::Mx => 15,
            RecordType::Txt => 16,
            RecordType::Aaaa => 28,
        }
    }

    pub fn from_code(code: u16) -> Option<RecordType> {
        [
            RecordType::A,
            RecordType::Ns,
            RecordType::Cname,
            RecordType::Soa,
            RecordType::Ptr,
            RecordType::Mx,
            RecordType::Txt,
            RecordType::Aaaa,
        ]
        .into_iter()
        .find(|t| t.code() == code)
    }

    /// `A`, `AAAA`, `MX`, ...
    pub fn name(self) -> &'static str {
        match self {
            RecordType::A => "A",
            RecordType::Ns => "NS",
            RecordType::Cname => "CNAME",
            RecordType::Soa => "SOA",
            RecordType::Ptr => "PTR",
            RecordType::Mx => "MX",
            RecordType::Txt => "TXT",
            RecordType::Aaaa => "AAAA",
        }
    }
}

/// Why a name can't be asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadName;

/// The query for `name` (with or without the final dot): recursion
/// desired, and EDNS so answers up to 4096 bytes fit in one datagram.
pub fn query(id: u16, name: &str, record_type: RecordType) -> Result<Vec<u8>, BadName> {
    let mut message = Vec::with_capacity(64);
    message.extend_from_slice(&id.to_be_bytes());
    // Flags: a standard query with recursion desired; one question, one
    // additional record (the EDNS OPT record).
    message.extend_from_slice(&[0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 1]);
    write_name(&mut message, name)?;
    message.extend_from_slice(&record_type.code().to_be_bytes());
    message.extend_from_slice(&[0, 1]);
    // OPT: root name, type 41, UDP size 4096, no extended flags, no data.
    message.extend_from_slice(&[0, 0, 41, 0x10, 0x00, 0, 0, 0, 0, 0, 0]);
    Ok(message)
}

/// The name a PTR query asks about: `4.3.2.1.in-addr.arpa` for 1.2.3.4.
pub fn reverse_name(address: IpAddr) -> String {
    match address {
        IpAddr::V4(v4) => {
            let [a, b, c, d] = v4.octets();
            format!("{d}.{c}.{b}.{a}.in-addr.arpa")
        }
        IpAddr::V6(v6) => {
            let mut name = String::with_capacity(72);
            for byte in v6.octets().iter().rev() {
                name.push_str(&format!("{:x}.{:x}.", byte & 0x0F, byte >> 4));
            }
            name.push_str("ip6.arpa");
            name
        }
    }
}

/// How the server answered: RFC 1035's response codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rcode {
    NoError,
    FormatError,
    ServerFailure,
    /// NXDOMAIN: the name does not exist.
    NoSuchName,
    NotImplemented,
    Refused,
    Other(u8),
}

/// One record of an answer, its data written out as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub name: String,
    /// `None` for a type DNS Lookup doesn't ask for.
    pub record_type: Option<RecordType>,
    pub ttl: u32,
    /// An address; a name; `10 mail.example.com` for MX; the text for TXT;
    /// `ns admin serial refresh retry expire minimum` for SOA.
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub rcode: Rcode,
    /// The answer didn't fit; what is here may be incomplete.
    pub truncated: bool,
    pub answers: Vec<Record>,
}

/// Why a datagram isn't the answer to the query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BadResponse {
    /// Cut short or malformed.
    Malformed,
    /// Not an answer to this query.
    NotOurs,
}

impl fmt::Display for BadResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            BadResponse::Malformed => "the answer was malformed",
            BadResponse::NotOurs => "the answer was not to this question",
        })
    }
}

/// Reads the answer to the query with this `id`.
pub fn parse_response(message: &[u8], id: u16) -> Result<Response, BadResponse> {
    let mut reader = Reader {
        message,
        position: 0,
    };
    if reader.u16()? != id {
        return Err(BadResponse::NotOurs);
    }
    let flags = reader.u16()?;
    if flags & 0x8000 == 0 {
        return Err(BadResponse::NotOurs);
    }
    let questions = reader.u16()?;
    let answers = reader.u16()?;
    reader.u16()?; // authority
    reader.u16()?; // additional
    for _ in 0..questions {
        reader.name()?;
        reader.skip(4)?;
    }
    let mut records = Vec::with_capacity(answers.into());
    for _ in 0..answers {
        let name = reader.name()?;
        let code = reader.u16()?;
        reader.u16()?; // class
        let ttl = reader.u32()?;
        let length = usize::from(reader.u16()?);
        let end = reader.position + length;
        if end > message.len() {
            return Err(BadResponse::Malformed);
        }
        let record_type = RecordType::from_code(code);
        let value = match record_type {
            Some(kind) => reader.data(kind, end)?,
            None => format!("type {code}, {length} bytes"),
        };
        reader.position = end;
        records.push(Record {
            name,
            record_type,
            ttl,
            value,
        });
    }
    let rcode = match flags & 0x000F {
        0 => Rcode::NoError,
        1 => Rcode::FormatError,
        2 => Rcode::ServerFailure,
        3 => Rcode::NoSuchName,
        4 => Rcode::NotImplemented,
        5 => Rcode::Refused,
        other => Rcode::Other(other as u8),
    };
    Ok(Response {
        rcode,
        truncated: flags & 0x0200 != 0,
        answers: records,
    })
}

fn write_name(message: &mut Vec<u8>, name: &str) -> Result<(), BadName> {
    let name = name.strip_suffix('.').unwrap_or(name);
    if name.is_empty() || name.len() > 253 {
        return Err(BadName);
    }
    for label in name.split('.') {
        if label.is_empty() || label.len() > 63 || !label.is_ascii() {
            return Err(BadName);
        }
        message.push(label.len() as u8);
        message.extend_from_slice(label.as_bytes());
    }
    message.push(0);
    Ok(())
}

struct Reader<'a> {
    message: &'a [u8],
    position: usize,
}

impl Reader<'_> {
    fn take(&mut self, count: usize) -> Result<&[u8], BadResponse> {
        let bytes = self
            .message
            .get(self.position..self.position + count)
            .ok_or(BadResponse::Malformed)?;
        self.position += count;
        Ok(bytes)
    }

    fn skip(&mut self, count: usize) -> Result<(), BadResponse> {
        self.take(count).map(|_| ())
    }

    fn u8(&mut self) -> Result<u8, BadResponse> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, BadResponse> {
        let bytes = self.take(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Result<u32, BadResponse> {
        let bytes = self.take(4)?;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// A name, following compression pointers; written without the final dot.
    fn name(&mut self) -> Result<String, BadResponse> {
        let mut labels: Vec<String> = Vec::new();
        let mut at = self.position;
        let mut resume = None;
        for _ in 0..128 {
            let length = *self.message.get(at).ok_or(BadResponse::Malformed)?;
            match length {
                0 => {
                    self.position = resume.unwrap_or(at + 1);
                    return Ok(labels.join("."));
                }
                l if l & 0xC0 == 0xC0 => {
                    let low = *self.message.get(at + 1).ok_or(BadResponse::Malformed)?;
                    resume.get_or_insert(at + 2);
                    at = usize::from(l & 0x3F) << 8 | usize::from(low);
                }
                l if l & 0xC0 == 0 => {
                    let label = self
                        .message
                        .get(at + 1..at + 1 + usize::from(l))
                        .ok_or(BadResponse::Malformed)?;
                    labels.push(String::from_utf8_lossy(label).into_owned());
                    at += 1 + usize::from(l);
                }
                _ => return Err(BadResponse::Malformed),
            }
        }
        Err(BadResponse::Malformed)
    }

    fn data(&mut self, kind: RecordType, end: usize) -> Result<String, BadResponse> {
        let length = end - self.position;
        Ok(match kind {
            RecordType::A => {
                let b = self.take(length)?;
                let octets: [u8; 4] = b.try_into().map_err(|_| BadResponse::Malformed)?;
                Ipv4Addr::from(octets).to_string()
            }
            RecordType::Aaaa => {
                let b = self.take(length)?;
                let octets: [u8; 16] = b.try_into().map_err(|_| BadResponse::Malformed)?;
                Ipv6Addr::from(octets).to_string()
            }
            RecordType::Ns | RecordType::Cname | RecordType::Ptr => self.name()?,
            RecordType::Mx => {
                let preference = self.u16()?;
                format!("{preference} {}", self.name()?)
            }
            RecordType::Txt => {
                let mut text = String::new();
                while self.position < end {
                    let count = usize::from(self.u8()?);
                    text.push_str(&String::from_utf8_lossy(self.take(count)?));
                }
                text
            }
            RecordType::Soa => {
                let primary = self.name()?;
                let admin = self.name()?;
                let numbers: Vec<String> = (0..5)
                    .map(|_| self.u32().map(|n| n.to_string()))
                    .collect::<Result<_, _>>()?;
                format!("{primary} {admin} {}", numbers.join(" "))
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reply to `query` with these answers: (type, ttl, data).
    fn reply(query: &[u8], rcode: u8, answers: &[(u16, u32, Vec<u8>)]) -> Vec<u8> {
        let question_end = query.len() - 11; // before the OPT record
        let mut message = query[..question_end].to_vec();
        message[2] = 0x81;
        message[3] = 0x80 | rcode;
        message[6..8].copy_from_slice(&(answers.len() as u16).to_be_bytes());
        message[10..12].copy_from_slice(&[0, 0]);
        for (kind, ttl, data) in answers {
            message.extend_from_slice(&[0xC0, 12]); // the question's name
            message.extend_from_slice(&kind.to_be_bytes());
            message.extend_from_slice(&[0, 1]);
            message.extend_from_slice(&ttl.to_be_bytes());
            message.extend_from_slice(&(data.len() as u16).to_be_bytes());
            message.extend_from_slice(data);
        }
        message
    }

    #[test]
    fn a_query_asks_one_question_with_recursion_and_edns() {
        let message = query(0x4D54, "example.com.", RecordType::Mx).unwrap();

        assert_eq!(&message[..12], [0x4D, 0x54, 1, 0, 0, 1, 0, 0, 0, 0, 0, 1]);
        assert_eq!(&message[12..25], b"\x07example\x03com\x00");
        assert_eq!(&message[25..29], [0, 15, 0, 1]);
        assert_eq!(&message[29..], [0, 0, 41, 0x10, 0, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn names_that_cannot_be_asked_are_refused() {
        for name in ["", ".", "a..b", &"x".repeat(64), "café.lab"] {
            assert_eq!(query(1, name, RecordType::A), Err(BadName), "{name:?}");
        }
    }

    #[test]
    fn reverse_names_for_v4_and_v6() {
        assert_eq!(
            reverse_name("192.168.50.20".parse().unwrap()),
            "20.50.168.192.in-addr.arpa"
        );
        assert_eq!(
            reverse_name("2001:db8::1".parse().unwrap()),
            "1.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.8.b.d.0.1.0.0.2.ip6.arpa"
        );
    }

    #[test]
    fn addresses_are_read() {
        let q = query(7, "intranet.lab", RecordType::A).unwrap();
        let mut six = vec![0x20, 0x01, 0x0d, 0xb8];
        six.extend_from_slice(&[0; 11]);
        six.push(1);
        let r = parse_response(
            &reply(&q, 0, &[(1, 300, vec![192, 168, 50, 20]), (28, 60, six)]),
            7,
        )
        .unwrap();

        assert_eq!(r.rcode, Rcode::NoError);
        assert_eq!(
            r.answers,
            [
                Record {
                    name: "intranet.lab".into(),
                    record_type: Some(RecordType::A),
                    ttl: 300,
                    value: "192.168.50.20".into(),
                },
                Record {
                    name: "intranet.lab".into(),
                    record_type: Some(RecordType::Aaaa),
                    ttl: 60,
                    value: "2001:db8::1".into(),
                },
            ]
        );
    }

    #[test]
    fn names_mail_text_and_soa_are_written_out() {
        let q = query(9, "example.com", RecordType::Soa).unwrap();
        // "mail" then a pointer to "example.com" at offset 12.
        let mx = [&[0, 10][..], b"\x04mail\xC0\x0C"].concat();
        let txt = [&b"\x0Bv=spf1 -all"[..], b"\x03 ok"].concat();
        let soa = [
            &b"\x03ns1\xC0\x0C\x0Ahostmaster\xC0\x0C"[..],
            &2024010101u32.to_be_bytes(),
            &7200u32.to_be_bytes(),
            &3600u32.to_be_bytes(),
            &1209600u32.to_be_bytes(),
            &300u32.to_be_bytes(),
        ]
        .concat();
        let r = parse_response(
            &reply(
                &q,
                0,
                &[
                    (15, 1, mx),
                    (16, 1, txt),
                    (6, 1, soa),
                    (5, 1, b"\x03www\xC0\x0C".to_vec()),
                ],
            ),
            9,
        )
        .unwrap();

        let values: Vec<_> = r.answers.iter().map(|a| a.value.as_str()).collect();
        assert_eq!(
            values,
            [
                "10 mail.example.com",
                "v=spf1 -all ok",
                "ns1.example.com hostmaster.example.com 2024010101 7200 3600 1209600 300",
                "www.example.com",
            ]
        );
    }

    #[test]
    fn a_missing_name_is_nxdomain_with_no_answers() {
        let q = query(3, "nowhere.example", RecordType::A).unwrap();

        let r = parse_response(&reply(&q, 3, &[]), 3).unwrap();

        assert_eq!(r.rcode, Rcode::NoSuchName);
        assert!(r.answers.is_empty());
    }

    #[test]
    fn answers_to_other_queries_and_broken_ones_are_refused() {
        let q = query(3, "example.com", RecordType::A).unwrap();
        let good = reply(&q, 0, &[(1, 1, vec![1, 2, 3, 4])]);

        assert_eq!(parse_response(&good, 4), Err(BadResponse::NotOurs));
        assert_eq!(parse_response(&q, 3), Err(BadResponse::NotOurs), "a query");
        assert_eq!(
            parse_response(&good[..good.len() - 2], 3),
            Err(BadResponse::Malformed)
        );
        // A pointer to itself never ends.
        let mut looped = good.clone();
        let at = looped.len() - 16;
        looped[at..at + 2].copy_from_slice(&[0xC0, at as u8]);
        assert_eq!(parse_response(&looped, 3), Err(BadResponse::Malformed));
    }

    #[test]
    fn types_not_asked_for_are_described() {
        let q = query(5, "example.com", RecordType::A).unwrap();

        let r = parse_response(&reply(&q, 0, &[(99, 1, vec![1, 2, 3])]), 5).unwrap();

        assert_eq!(r.answers[0].record_type, None);
        assert_eq!(r.answers[0].value, "type 99, 3 bytes");
    }
}
