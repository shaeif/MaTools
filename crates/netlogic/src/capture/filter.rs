//! Filters over captured packets, in Wireshark's display filter language as
//! far as the fields here go: `ip.addr == 10.0.0.0/8 && !(tcp.port == 443)`,
//! `dns`, `tcp.analysis.retransmission`. Text in quotes finds packets whose
//! line in the list has it.

use std::net::IpAddr;

use super::decode::{Facts, flag, is_protocol};
use super::streams::{Note, Stream};

/// A packet to try a filter on.
pub struct Subject<'a> {
    /// Its number in the capture.
    pub number: u64,
    /// Its length on the wire.
    pub length: u32,
    pub source: &'a str,
    pub destination: &'a str,
    pub protocol: &'a str,
    pub info: &'a str,
    pub facts: &'a Facts,
    pub stream: Option<Stream>,
    pub note: Option<Note>,
    pub data: &'a [u8],
}

/// A filter that was read.
#[derive(Debug, Clone, PartialEq)]
pub struct Filter(Option<Test>);

#[derive(Debug, Clone, PartialEq)]
enum Test {
    Any(Vec<Test>),
    All(Vec<Test>),
    Not(Box<Test>),
    /// A protocol is in the packet.
    Protocol(String),
    /// A field is there (and, for a flag, set).
    Present(Field),
    Number(Field, Compare, u64),
    Address(Field, bool, IpAddr, u8),
    Mac(Field, bool, [u8; 6]),
    /// The field holds this text, in any case.
    Contains(Field, String),
    /// The packet's line holds this text, in any case.
    Text(String),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Compare {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Side {
    Either,
    Source,
    Destination,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Field {
    FrameNumber,
    FrameLength,
    /// The bytes of the whole packet.
    Frame,
    Mac(Side),
    Vlan,
    /// IPv6 if true, else IPv4: as in Wireshark, a packet of the other kind
    /// has no such field.
    Address(bool, Side),
    Port(Option<bool>, Side),
    Stream(bool),
    DataLength(bool),
    Window,
    Flag(u8),
    /// `None`: anything noted.
    Noted(Option<Note>),
    Info,
}

/// The fields, by Wireshark's names.
fn field(name: &str) -> Option<Field> {
    use Side::*;
    Some(match name {
        "frame" => Field::Frame,
        "frame.number" => Field::FrameNumber,
        "frame.len" => Field::FrameLength,
        "eth.addr" => Field::Mac(Either),
        "eth.src" => Field::Mac(Source),
        "eth.dst" => Field::Mac(Destination),
        "vlan.id" => Field::Vlan,
        "ip.addr" => Field::Address(false, Either),
        "ip.src" => Field::Address(false, Source),
        "ip.dst" => Field::Address(false, Destination),
        "ipv6.addr" => Field::Address(true, Either),
        "ipv6.src" => Field::Address(true, Source),
        "ipv6.dst" => Field::Address(true, Destination),
        "port" => Field::Port(None, Either),
        "tcp.port" => Field::Port(Some(true), Either),
        "tcp.srcport" => Field::Port(Some(true), Source),
        "tcp.dstport" => Field::Port(Some(true), Destination),
        "udp.port" => Field::Port(Some(false), Either),
        "udp.srcport" => Field::Port(Some(false), Source),
        "udp.dstport" => Field::Port(Some(false), Destination),
        "tcp.stream" => Field::Stream(true),
        "udp.stream" => Field::Stream(false),
        "tcp.len" => Field::DataLength(true),
        "udp.length" => Field::DataLength(false),
        "tcp.window_size" => Field::Window,
        "tcp.flags.syn" => Field::Flag(flag::SYN),
        "tcp.flags.ack" => Field::Flag(flag::ACK),
        "tcp.flags.fin" => Field::Flag(flag::FIN),
        "tcp.flags.reset" => Field::Flag(flag::RST),
        "tcp.flags.push" => Field::Flag(flag::PSH),
        "tcp.analysis.flags" => Field::Noted(None),
        "tcp.analysis.retransmission" => Field::Noted(Some(Note::Retransmission)),
        "tcp.analysis.out_of_order" => Field::Noted(Some(Note::OutOfOrder)),
        "tcp.analysis.lost_segment" => Field::Noted(Some(Note::MissingBefore)),
        "tcp.analysis.duplicate_ack" => Field::Noted(Some(Note::DuplicateAck)),
        "tcp.analysis.zero_window" => Field::Noted(Some(Note::ZeroWindow)),
        "tcp.analysis.keep_alive" => Field::Noted(Some(Note::KeepAlive)),
        "info" => Field::Info,
        _ => return None,
    })
}

impl Filter {
    /// Reads a filter; empty lets everything through. The error says what
    /// is wrong, for the person who typed it.
    pub fn parse(text: &str) -> Result<Filter, String> {
        let tokens = tokens(text)?;
        if tokens.is_empty() {
            return Ok(Filter(None));
        }
        let mut reader = Reader {
            tokens,
            at: 0,
            depth: 0,
        };
        let test = reader.any()?;
        match reader.next() {
            None => Ok(Filter(Some(test))),
            Some(token) => Err(format!("“{}” is not expected there", token.text())),
        }
    }

    /// Whether it lets every packet through.
    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    pub fn matches(&self, packet: &Subject) -> bool {
        self.0.as_ref().is_none_or(|test| test.matches(packet))
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Word(String),
    Quoted(String),
    /// `==`, `(`, `&&` and so on.
    Sign(&'static str),
}

impl Token {
    fn text(&self) -> &str {
        match self {
            Token::Word(text) | Token::Quoted(text) => text,
            Token::Sign(sign) => sign,
        }
    }
}

fn tokens(text: &str) -> Result<Vec<Token>, String> {
    const SIGNS: [&str; 11] = ["&&", "||", "==", "!=", "<=", ">=", "<", ">", "!", "(", ")"];
    let mut tokens = Vec::new();
    let mut rest = text.trim_start();
    while let Some(first) = rest.chars().next() {
        if let Some(sign) = SIGNS.into_iter().find(|sign| rest.starts_with(sign)) {
            tokens.push(Token::Sign(sign));
            rest = &rest[sign.len()..];
        } else if first == '"' {
            let (quoted, after) = rest[1..]
                .split_once('"')
                .ok_or("the closing quote is missing")?;
            tokens.push(Token::Quoted(quoted.to_string()));
            rest = after;
        } else {
            let end = rest
                .find(|c: char| c.is_whitespace() || "&|=!<>()\"".contains(c))
                .unwrap_or(rest.len());
            if end == 0 {
                return Err(format!("“{first}” can’t be used like that"));
            }
            let word = &rest[..end];
            tokens.push(match word.to_ascii_lowercase().as_str() {
                "and" => Token::Sign("&&"),
                "or" => Token::Sign("||"),
                "not" => Token::Sign("!"),
                "eq" => Token::Sign("=="),
                "ne" => Token::Sign("!="),
                "lt" => Token::Sign("<"),
                "gt" => Token::Sign(">"),
                "le" => Token::Sign("<="),
                "ge" => Token::Sign(">="),
                _ => Token::Word(word.to_string()),
            });
            rest = &rest[end..];
        }
        rest = rest.trim_start();
    }
    Ok(tokens)
}

struct Reader {
    tokens: Vec<Token>,
    at: usize,
    depth: usize,
}

impl Reader {
    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.at).cloned();
        self.at += 1;
        token
    }

    fn take(&mut self, sign: &'static str) -> bool {
        let there = self.tokens.get(self.at) == Some(&Token::Sign(sign));
        self.at += usize::from(there);
        there
    }

    fn any(&mut self) -> Result<Test, String> {
        let mut tests = vec![self.all()?];
        while self.take("||") {
            tests.push(self.all()?);
        }
        Ok(one_or(tests, Test::Any))
    }

    fn all(&mut self) -> Result<Test, String> {
        let mut tests = vec![self.single()?];
        while self.take("&&") {
            tests.push(self.single()?);
        }
        Ok(one_or(tests, Test::All))
    }

    fn single(&mut self) -> Result<Test, String> {
        self.depth += 1;
        if self.depth > 50 {
            return Err("it is nested too deeply".into());
        }
        let test = self.term();
        self.depth -= 1;
        test
    }

    fn term(&mut self) -> Result<Test, String> {
        match self.next() {
            Some(Token::Sign("!")) => Ok(Test::Not(Box::new(self.single()?))),
            Some(Token::Sign("(")) => {
                let test = self.any()?;
                if !self.take(")") {
                    return Err("a “)” is missing".into());
                }
                Ok(test)
            }
            Some(Token::Quoted(text)) => Ok(Test::Text(text.to_lowercase())),
            Some(Token::Word(word)) => self.about(&word),
            Some(Token::Sign(sign)) => Err(format!("“{sign}” is not expected there")),
            None => Err("it ends too early".into()),
        }
    }

    /// What starts with a field or protocol.
    fn about(&mut self, word: &str) -> Result<Test, String> {
        let name = word.to_ascii_lowercase();
        if let Some(Token::Word(next)) = self.tokens.get(self.at)
            && next.eq_ignore_ascii_case("contains")
        {
            self.at += 1;
            let (Some(Token::Quoted(text)) | Some(Token::Word(text))) = self.next() else {
                return Err("“contains” needs text after it".into());
            };
            return match field(&name) {
                Some(field @ (Field::Frame | Field::Info)) => {
                    Ok(Test::Contains(field, text.to_lowercase()))
                }
                _ => Err("“contains” works with frame and info".into()),
            };
        }
        let compare = match self.tokens.get(self.at) {
            Some(Token::Sign("==")) => Some(Compare::Equal),
            Some(Token::Sign("!=")) => Some(Compare::NotEqual),
            Some(Token::Sign("<")) => Some(Compare::Less),
            Some(Token::Sign("<=")) => Some(Compare::LessOrEqual),
            Some(Token::Sign(">")) => Some(Compare::Greater),
            Some(Token::Sign(">=")) => Some(Compare::GreaterOrEqual),
            _ => None,
        };
        let Some(compare) = compare else {
            // Wireshark's names for these.
            let protocol = match name.as_str() {
                "eth" => "ethernet",
                "ip" => "ipv4",
                other => other,
            };
            if is_protocol(protocol) {
                return Ok(Test::Protocol(protocol.to_string()));
            }
            return match field(&name) {
                Some(field) => Ok(Test::Present(field)),
                None => Err(format!(
                    "“{word}” is not a protocol or field MaTools knows; put text to search for in quotes"
                )),
            };
        };
        self.at += 1;
        let field = field(&name).ok_or_else(|| format!("“{word}” is not a field MaTools knows"))?;
        let value = match self.next() {
            Some(Token::Word(value) | Token::Quoted(value)) => value,
            _ => return Err(format!("a value is missing after “{word}”")),
        };
        value_test(field, word, compare, &value)
    }
}

fn one_or(mut tests: Vec<Test>, many: fn(Vec<Test>) -> Test) -> Test {
    if tests.len() == 1 {
        tests.remove(0)
    } else {
        many(tests)
    }
}

fn value_test(field: Field, name: &str, compare: Compare, value: &str) -> Result<Test, String> {
    let equal = match compare {
        Compare::Equal => Some(true),
        Compare::NotEqual => Some(false),
        _ => None,
    };
    match field {
        Field::Address(v6, _) => {
            let equal = equal.ok_or("addresses can only be == or !=")?;
            let (address, prefix) = match value.split_once('/') {
                Some((address, prefix)) => (address, Some(prefix)),
                None => (value, None),
            };
            let wrong = || format!("“{value}” is not an IP address or subnet");
            let address: IpAddr = address.parse().map_err(|_| wrong())?;
            if address.is_ipv6() != v6 {
                let fitting = if v6 { "ip" } else { "ipv6" };
                let part = name.rsplit('.').next().unwrap_or_default();
                return Err(format!("use {fitting}.{part} for “{value}”"));
            }
            let longest = if v6 { 128 } else { 32 };
            let prefix = match prefix {
                Some(prefix) => prefix.parse().ok().filter(|p| *p <= longest),
                None => Some(longest),
            }
            .ok_or_else(wrong)?;
            Ok(Test::Address(field, equal, address, prefix))
        }
        Field::Mac(_) => {
            let equal = equal.ok_or("addresses can only be == or !=")?;
            let bytes: Option<Vec<u8>> = value
                .split([':', '-'])
                .map(|part| u8::from_str_radix(part, 16).ok())
                .collect();
            let mac = bytes
                .and_then(|bytes| bytes.try_into().ok())
                .ok_or_else(|| format!("“{value}” is not a MAC address"))?;
            Ok(Test::Mac(field, equal, mac))
        }
        Field::Frame | Field::Info => Err(format!("use “{name} contains” with this")),
        _ => {
            let number = match value.to_ascii_lowercase().as_str() {
                "true" => Ok(1),
                "false" => Ok(0),
                value => match value.strip_prefix("0x") {
                    Some(hex) => u64::from_str_radix(hex, 16),
                    None => value.parse(),
                },
            }
            .map_err(|_| format!("“{value}” is not a number"))?;
            Ok(Test::Number(field, compare, number))
        }
    }
}

/// One of a pair, or both, by side.
fn pick<T: Copy>(side: Side, (source, destination): (T, T)) -> [Option<T>; 2] {
    match side {
        Side::Either => [Some(source), Some(destination)],
        Side::Source => [Some(source), None],
        Side::Destination => [None, Some(destination)],
    }
}

fn in_subnet(address: IpAddr, subnet: IpAddr, prefix: u8) -> bool {
    let (address, subnet, width) = match (address, subnet) {
        (IpAddr::V4(a), IpAddr::V4(b)) => (u128::from(a.to_bits()), u128::from(b.to_bits()), 32),
        (IpAddr::V6(a), IpAddr::V6(b)) => (a.to_bits(), b.to_bits(), 128),
        _ => return false,
    };
    prefix == 0 || (address ^ subnet) >> (width - prefix) == 0
}

impl Test {
    fn matches(&self, packet: &Subject) -> bool {
        match self {
            Test::Any(tests) => tests.iter().any(|test| test.matches(packet)),
            Test::All(tests) => tests.iter().all(|test| test.matches(packet)),
            Test::Not(test) => !test.matches(packet),
            Test::Protocol(name) => packet
                .facts
                .protocols
                .iter()
                .any(|protocol| protocol.eq_ignore_ascii_case(name)),
            Test::Present(field) => {
                let numbers = numbers(*field, packet);
                match field {
                    // A flag that is there but not set doesn't count.
                    Field::Flag(_) => numbers.contains(&Some(1)),
                    Field::Address(v6, _) => addresses(packet, *v6).is_some(),
                    Field::Mac(_) => packet.facts.macs.is_some(),
                    Field::Frame | Field::Info => true,
                    _ => numbers.iter().any(Option::is_some),
                }
            }
            Test::Number(field, compare, value) => {
                let numbers = numbers(*field, packet);
                let mut there = numbers.into_iter().flatten();
                match compare {
                    // Neither port, if there are any.
                    Compare::NotEqual => {
                        numbers.iter().any(Option::is_some) && there.all(|n| n != *value)
                    }
                    Compare::Equal => there.any(|n| n == *value),
                    Compare::Less => there.any(|n| n < *value),
                    Compare::LessOrEqual => there.any(|n| n <= *value),
                    Compare::Greater => there.any(|n| n > *value),
                    Compare::GreaterOrEqual => there.any(|n| n >= *value),
                }
            }
            Test::Address(field, equal, address, prefix) => {
                let Field::Address(v6, side) = *field else {
                    return false;
                };
                let Some(pair) = addresses(packet, v6) else {
                    return false;
                };
                let found = pick(side, pair)
                    .into_iter()
                    .flatten()
                    .any(|a| in_subnet(a, *address, *prefix));
                found == *equal
            }
            Test::Mac(field, equal, mac) => {
                let (Field::Mac(side), Some(pair)) = (*field, packet.facts.macs) else {
                    return false;
                };
                pick(side, pair).contains(&Some(*mac)) == *equal
            }
            Test::Contains(Field::Frame, text) => {
                let text = text.as_bytes();
                text.is_empty()
                    || packet
                        .data
                        .windows(text.len())
                        .any(|part| part.eq_ignore_ascii_case(text))
            }
            Test::Contains(_, text) => packet.info.to_lowercase().contains(text),
            Test::Text(text) => [
                packet.source,
                packet.destination,
                packet.protocol,
                packet.info,
            ]
            .iter()
            .any(|part| part.to_lowercase().contains(text)),
        }
    }
}

/// The packet's addresses, if they are of this kind.
fn addresses(packet: &Subject, v6: bool) -> Option<(IpAddr, IpAddr)> {
    packet
        .facts
        .addresses
        .filter(|(source, _)| source.is_ipv6() == v6)
}

/// The field's values in the packet: two for a port on either side.
fn numbers(field: Field, packet: &Subject) -> [Option<u64>; 2] {
    let ports = packet.facts.ports.as_ref();
    let tcp = ports.and_then(|ports| ports.tcp);
    let one = |number: Option<u64>| [number, None];
    match field {
        Field::FrameNumber => one(Some(packet.number)),
        Field::FrameLength => one(Some(packet.length.into())),
        Field::Vlan => one(packet.facts.vlan.map(u64::from)),
        Field::Port(kind, side) => {
            match ports.filter(|p| kind.is_none_or(|tcp| p.tcp.is_some() == tcp)) {
                Some(ports) => pick(side, (ports.source.into(), ports.destination.into())),
                None => [None, None],
            }
        }
        Field::Stream(tcp) => one(packet
            .stream
            .filter(|stream| stream.tcp == tcp)
            .map(|stream| stream.number.into())),
        Field::DataLength(tcp) => one(ports
            .filter(|ports| ports.tcp.is_some() == tcp)
            .map(|ports| ports.length.into())),
        Field::Window => one(tcp.map(|tcp| tcp.window.into())),
        Field::Flag(bit) => one(tcp.map(|tcp| u64::from(tcp.flags & bit != 0))),
        Field::Noted(which) => one(packet
            .note
            .filter(|note| which.is_none_or(|which| which == *note))
            .map(|_| 1)),
        Field::Frame | Field::Info | Field::Mac(_) | Field::Address(..) => [None, None],
    }
}

#[cfg(test)]
mod tests {
    use super::super::decode::{Ports, Tcp};
    use super::*;

    /// A TLS packet from 10.1.2.3:50000 to 192.168.1.1:443, sent again.
    fn matches(filter: &str) -> bool {
        let facts = Facts {
            protocols: vec!["Ethernet", "IPv4", "TCP", "TLS"],
            macs: Some(([0, 1, 2, 3, 4, 5], [0xAA; 6])),
            vlan: Some(20),
            addresses: Some(([10, 1, 2, 3].into(), [192, 168, 1, 1].into())),
            ports: Some(Ports {
                source: 50000,
                destination: 443,
                data: 0..0,
                length: 517,
                tcp: Some(Tcp {
                    sequence: 1,
                    acknowledged: 1,
                    flags: flag::ACK | flag::PSH,
                    window: 1024,
                }),
            }),
        };
        Filter::parse(filter)
            .unwrap_or_else(|error| panic!("{filter}: {error}"))
            .matches(&Subject {
                number: 7,
                length: 571,
                source: "10.1.2.3",
                destination: "192.168.1.1",
                protocol: "TLS",
                info: "50000 → 443 client hello for lab.lan",
                facts: &facts,
                stream: Some(Stream {
                    tcp: true,
                    number: 3,
                }),
                note: Some(Note::Retransmission),
                data: b"\x16\x03Lab.lan",
            })
    }

    #[test]
    fn lets_matching_packets_through() {
        for filter in [
            "",
            "  ",
            "tcp",
            "TLS",
            "ip && eth",
            "ip.addr == 10.1.2.3",
            "ip.addr==10.0.0.0/8",
            "ip.src == 10.1.2.3 and ip.dst == 192.168.1.0/24",
            "tcp.port == 443",
            "port eq 443",
            "tcp.dstport < 1024",
            "tcp.flags.push == 1",
            "tcp.flags.ack",
            "tcp.flags.syn == 0",
            "tcp.stream == 3",
            "tcp.analysis.retransmission",
            "tcp.analysis.flags && tcp.len > 0",
            "vlan.id == 20",
            "eth.src == 00:01:02:03:04:05",
            "eth.addr == AA-AA-AA-AA-AA-AA",
            "frame.len >= 571",
            "frame.number == 0x7",
            "frame contains \"lab.LAN\"",
            "info contains hello",
            "\"client hello\"",
            "!dns",
            "not (dns or arp)",
            "udp || tcp && tls",
            "tcp.port != 80",
        ] {
            assert!(matches(filter), "{filter}");
        }
    }

    #[test]
    fn keeps_the_others_out() {
        for filter in [
            "udp",
            "dns",
            "!tcp",
            "ip.addr == 10.1.2.4",
            "ip.src == 192.168.1.1",
            "ip.addr != 10.1.2.3",
            "ipv6.addr != ::1",
            "ipv6.addr",
            "udp.port == 443",
            "tcp.port != 443",
            "tcp.flags.syn",
            "tcp.flags.syn == 1",
            "udp.stream == 3",
            "tcp.analysis.zero_window",
            "(udp || tcp) && arp",
            "\"server hello\"",
        ] {
            assert!(!matches(filter), "{filter}");
        }
    }

    #[test]
    fn says_what_is_wrong() {
        for (filter, says) in [
            ("tcp.port ==", "a value is missing"),
            ("tcp.port == https", "not a number"),
            ("ip.addr == 10.1.2", "not an IP address"),
            ("ip.addr == 10.0.0.0/33", "not an IP address"),
            ("ip.src == ::1", "use ipv6.src for “::1”"),
            ("ipv6.addr == 10.0.0.1", "use ip.addr"),
            ("eth.addr == 00:01", "not a MAC address"),
            ("hello", "put text to search for in quotes"),
            ("made.up == 1", "not a field"),
            ("(tcp", "“)” is missing"),
            ("tcp udp", "not expected"),
            ("tcp &&", "ends too early"),
            ("\"open", "closing quote"),
            ("tcp = 1", "can’t be used"),
            ("tcp & udp", "can’t be used"),
        ] {
            let error = Filter::parse(filter).unwrap_err();
            assert!(error.contains(says), "{filter}: {error}");
        }
        assert!(Filter::parse(&"(".repeat(10_000)).is_err());
        assert!(Filter::parse(&"!".repeat(10_000)).is_err());
    }
}
