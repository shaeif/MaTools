//! What a captured packet is, in a line and layer by layer. A packet cut
//! short, or malformed, shows as much as can be read: never an error.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::ops::Range;

use super::link;
use crate::oui;

/// A packet as the list shows it, and its layers for the details.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Decoded {
    /// Addresses without ports: IP if there is one, else MAC.
    pub source: String,
    pub destination: String,
    /// The innermost protocol recognised, e.g. `DNS`.
    pub protocol: String,
    /// In a few words, e.g. `51514 → 443 [SYN] win 64240`.
    pub info: String,
    pub facts: Facts,
    /// Outermost first; only from [`dissect`].
    pub layers: Vec<Layer>,
}

/// What filters, streams and statistics go by.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Facts {
    /// Every protocol recognised, outermost first.
    pub protocols: Vec<&'static str>,
    /// Source and destination.
    pub macs: Option<([u8; 6], [u8; 6])>,
    /// The innermost tag's.
    pub vlan: Option<u16>,
    pub addresses: Option<(IpAddr, IpAddr)>,
    pub ports: Option<Ports>,
}

/// The TCP or UDP part of a packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ports {
    pub source: u16,
    pub destination: u16,
    /// Where the data kept is in the packet.
    pub data: Range<usize>,
    /// How much data was sent, also if less was kept.
    pub length: u32,
    /// `None` for UDP.
    pub tcp: Option<Tcp>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tcp {
    pub sequence: u32,
    pub acknowledged: u32,
    /// As in the header, see [`flag`].
    pub flags: u8,
    pub window: u16,
}

pub mod flag {
    pub const FIN: u8 = 0x01;
    pub const SYN: u8 = 0x02;
    pub const RST: u8 = 0x04;
    pub const PSH: u8 = 0x08;
    pub const ACK: u8 = 0x10;
    pub const URG: u8 = 0x20;
}

/// One protocol's part of a packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    pub name: String,
    pub summary: String,
    /// The bytes it takes up in the packet.
    pub start: usize,
    pub length: usize,
    /// Names and values, in order.
    pub fields: Vec<(String, String)>,
}

/// Decodes a packet from a capture of `link_type` (libpcap's `DLT_`),
/// without its layers.
pub fn decode(link_type: i32, data: &[u8]) -> Decoded {
    read(link_type, data, false)
}

/// Decodes a packet with its layers.
pub fn dissect(link_type: i32, data: &[u8]) -> Decoded {
    read(link_type, data, true)
}

/// What is being decoded.
struct Out {
    decoded: Decoded,
    /// Where the packet starts in memory, to tell where a part of it is.
    base: usize,
    layers: bool,
}

impl std::ops::Deref for Out {
    type Target = Decoded;
    fn deref(&self) -> &Decoded {
        &self.decoded
    }
}

impl std::ops::DerefMut for Out {
    fn deref_mut(&mut self) -> &mut Decoded {
        &mut self.decoded
    }
}

impl Out {
    /// Where `part` starts in the packet.
    fn offset(&self, part: &[u8]) -> usize {
        part.as_ptr() as usize - self.base
    }

    /// Notes a protocol, in the first `length` bytes of `part`.
    fn layer(
        &mut self,
        name: &'static str,
        part: &[u8],
        length: usize,
        summary: impl FnOnce() -> String,
        fields: impl FnOnce() -> Vec<(&'static str, String)>,
    ) {
        self.facts.protocols.push(name);
        if self.layers {
            let layer = Layer {
                name: name.into(),
                summary: summary(),
                start: self.offset(part),
                length: length.min(part.len()),
                fields: fields()
                    .into_iter()
                    .map(|(name, value)| (name.to_string(), value))
                    .collect(),
            };
            self.decoded.layers.push(layer);
        }
    }

    /// A protocol with nothing more to say than its name.
    fn plain(&mut self, name: &'static str, part: &[u8], info: impl Into<String>) {
        set(self, name, info);
        let summary = self.info.clone();
        self.layer(name, part, part.len(), || summary, Vec::new);
    }
}

fn read(link_type: i32, data: &[u8], layers: bool) -> Decoded {
    let mut out = Out {
        decoded: Decoded::default(),
        base: data.as_ptr() as usize,
        layers,
    };
    let read = match link_type {
        link::ETHERNET => ethernet(&mut out, data),
        link::NULL => data.get(4..).and_then(|packet| ip(&mut out, packet)),
        link::RAW => ip(&mut out, data),
        _ => {
            set(&mut out, "Unknown", format!("link type {link_type}"));
            Some(())
        }
    };
    let mut out = out.decoded;
    if read.is_none() {
        if out.protocol.is_empty() {
            out.protocol = "Unknown".into();
        }
        if out.info.is_empty() {
            out.info = "cut short".into();
        }
    }
    out
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn mac(data: &[u8]) -> String {
    data.iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(":")
}

fn ipv4(data: &[u8], at: usize) -> Option<Ipv4Addr> {
    u32_at(data, at).map(Ipv4Addr::from)
}

fn ipv6(data: &[u8], at: usize) -> Option<Ipv6Addr> {
    let bytes: [u8; 16] = data.get(at..at + 16)?.try_into().ok()?;
    Some(Ipv6Addr::from(bytes))
}

fn set(out: &mut Out, protocol: &str, info: impl Into<String>) {
    out.protocol = protocol.into();
    out.info = info.into();
}

/// `00:1b:54:aa:bb:8c (Cisco Systems, Inc)`.
fn mac_with_vendor(data: &[u8]) -> String {
    let mac = mac(data);
    match oui::vendor(&mac) {
        Some(vendor) => format!("{mac} ({vendor})"),
        None if data[0] & 1 != 0 => format!("{mac} (group)"),
        None => mac,
    }
}

fn hex(value: impl Into<u32>) -> String {
    format!("0x{:04x}", value.into())
}

fn ethernet(out: &mut Out, data: &[u8]) -> Option<()> {
    let destination: [u8; 6] = data.get(0..6)?.try_into().ok()?;
    let source: [u8; 6] = data.get(6..12)?.try_into().ok()?;
    out.destination = mac(&destination);
    out.source = mac(&source);
    out.facts.macs = Some((source, destination));
    set(out, "Ethernet", "");
    let mut kind = u16_at(data, 12)?;
    let mut at = 14;
    out.layer(
        "Ethernet",
        data,
        14,
        || format!("{} → {}", mac(&source), mac(&destination)),
        || {
            vec![
                ("Destination", mac_with_vendor(&destination)),
                ("Source", mac_with_vendor(&source)),
                (
                    if kind <= 0x05DC { "Length" } else { "Type" },
                    if kind <= 0x05DC {
                        kind.to_string()
                    } else {
                        hex(kind)
                    },
                ),
            ]
        },
    );
    // 802.1Q, Q-in-Q and the older 0x9100.
    while matches!(kind, 0x8100 | 0x88A8 | 0x9100) {
        let tag = u16_at(data, at)?;
        kind = u16_at(data, at + 2)?;
        let vlan = tag & 0x0FFF;
        out.facts.vlan = Some(vlan);
        out.layer(
            "VLAN",
            &data[at..],
            4,
            || format!("{vlan}, priority {}", tag >> 13),
            || {
                vec![
                    ("VLAN ID", vlan.to_string()),
                    ("Priority", (tag >> 13).to_string()),
                    ("Type", hex(kind)),
                ]
            },
        );
        at += 4;
    }
    let payload = data.get(at..)?;
    match kind {
        0..=0x05DC => llc(out, &destination, data, payload),
        0x0800 | 0x86DD => ip(out, payload),
        0x0806 => arp(out, payload),
        0x888E => {
            out.plain("EAPOL", payload, "802.1X authentication");
            Some(())
        }
        0x88CC => neighbor(out, "LLDP", data),
        0x8863 | 0x8864 => {
            let info = if kind == 0x8863 {
                "discovery"
            } else {
                "session"
            };
            out.plain("PPPoE", payload, info);
            Some(())
        }
        _ => {
            out.info = format!("type {}, {} bytes", hex(kind), payload.len());
            Some(())
        }
    }
}

/// 802.3 frames with an LLC header: spanning tree, CDP and the like.
fn llc(out: &mut Out, destination: &[u8], frame: &[u8], payload: &[u8]) -> Option<()> {
    match (payload.get(0..2)?, payload.get(3..8)) {
        ([0x42, 0x42], _) => stp(out, payload.get(3..)?, "spanning tree"),
        (_, Some([0x00, 0x00, 0x0C, 0x20, 0x00])) => neighbor(out, "CDP", frame),
        (_, Some([0x00, 0x00, 0x0C, 0x01, 0x0B])) => {
            stp(out, payload.get(8..)?, "spanning tree (PVST+)")
        }
        _ if destination == [0x01, 0x80, 0xC2, 0, 0, 0] => {
            out.plain("STP", payload, "spanning tree");
            Some(())
        }
        _ => {
            out.plain("LLC", payload, "802.3 frame");
            Some(())
        }
    }
}

fn stp(out: &mut Out, data: &[u8], what: &str) -> Option<()> {
    let bridge = |at: usize| -> Option<String> {
        Some(format!(
            "{} / {}",
            u16_at(data, at)?,
            mac(data.get(at + 2..at + 8)?)
        ))
    };
    let kind = *data.get(3).unwrap_or(&0);
    let info = match (kind, bridge(5), u32_at(data, 13)) {
        (0x80, _, _) => format!("{what}, topology change"),
        (_, Some(root), Some(cost)) => format!("{what}, root {root}, cost {cost}"),
        _ => what.to_string(),
    };
    set(out, "STP", info.clone());
    out.layer(
        "STP",
        data,
        data.len(),
        || info,
        || {
            let mut fields = vec![(
                "Version",
                match data.get(2) {
                    Some(0) => "STP".into(),
                    Some(2) => "RSTP".into(),
                    Some(3) => "MSTP".into(),
                    _ => "unknown".into(),
                },
            )];
            fields.extend(bridge(5).map(|b| ("Root bridge", b)));
            fields.extend(u32_at(data, 13).map(|c| ("Root path cost", c.to_string())));
            fields.extend(bridge(17).map(|b| ("Bridge", b)));
            fields.extend(u16_at(data, 25).map(|p| ("Port", hex(p))));
            fields
        },
    );
    Some(())
}

/// LLDP or CDP, read by the Neighbor Discovery decoder.
fn neighbor(out: &mut Out, name: &'static str, frame: &[u8]) -> Option<()> {
    let heard = crate::neighbors::decode(frame);
    let info = heard
        .as_ref()
        .and_then(|d| {
            let name = d.name.as_ref().or(d.chassis.as_ref())?;
            Some(match &d.port {
                Some(port) => format!("{name} port {port}"),
                None => name.clone(),
            })
        })
        .unwrap_or_else(|| "neighbor announcement".into());
    set(out, name, info.clone());
    out.layer(
        name,
        &frame[14.min(frame.len())..],
        frame.len(),
        || info,
        || {
            let Some(d) = heard else { return Vec::new() };
            let mut fields = Vec::new();
            fields.extend(d.name.map(|v| ("Name", v)));
            fields.extend(d.chassis.map(|v| ("Chassis", v)));
            fields.extend(d.port.map(|v| ("Port", v)));
            fields.extend(d.port_description.map(|v| ("Port description", v)));
            fields.extend(d.management.iter().map(|v| ("Management", v.to_string())));
            fields.extend(d.native_vlan.map(|v| ("Native VLAN", v.to_string())));
            fields.extend(d.voice_vlan.map(|v| ("Voice VLAN", v.to_string())));
            fields.extend(d.platform.map(|v| ("Platform", v)));
            fields.extend(d.software.map(|v| ("Software", v)));
            fields
        },
    );
    Some(())
}

fn arp(out: &mut Out, data: &[u8]) -> Option<()> {
    set(out, "ARP", "");
    let operation = u16_at(data, 6)?;
    let sender_mac = mac(data.get(8..14)?);
    let sender = ipv4(data, 14)?;
    let target_mac = mac(data.get(18..24)?);
    let target = ipv4(data, 24)?;
    out.info = match operation {
        1 if sender == target => format!("{sender} announces itself"),
        1 => format!("who has {target}? tell {sender}"),
        2 => format!("{sender} is at {sender_mac}"),
        _ => format!("operation {operation}"),
    };
    let info = out.info.clone();
    out.layer(
        "ARP",
        data,
        28,
        || info,
        || {
            vec![
                (
                    "Operation",
                    match operation {
                        1 => "request".into(),
                        2 => "reply".into(),
                        _ => operation.to_string(),
                    },
                ),
                ("Sender MAC", sender_mac),
                ("Sender IP", sender.to_string()),
                ("Target MAC", target_mac),
                ("Target IP", target.to_string()),
            ]
        },
    );
    Some(())
}

fn ip(out: &mut Out, data: &[u8]) -> Option<()> {
    match data.first()? >> 4 {
        4 => ip4(out, data),
        6 => ip6(out, data),
        _ => {
            set(out, "Unknown", "not IP");
            Some(())
        }
    }
}

fn protocol_name(number: u8) -> &'static str {
    match number {
        1 => "ICMP",
        2 => "IGMP",
        4 | 41 => "IP in IP",
        6 => "TCP",
        17 => "UDP",
        47 => "GRE",
        50 => "ESP",
        51 => "AH",
        58 => "ICMPv6",
        88 => "EIGRP",
        89 => "OSPF",
        112 => "VRRP",
        132 => "SCTP",
        _ => "",
    }
}

fn addresses(out: &mut Out, source: IpAddr, destination: IpAddr) {
    out.source = source.to_string();
    out.destination = destination.to_string();
    out.facts.addresses = Some((source, destination));
}

fn ip4(out: &mut Out, data: &[u8]) -> Option<()> {
    set(out, "IPv4", "");
    let (source, destination) = (ipv4(data, 12)?, ipv4(data, 16)?);
    addresses(out, source.into(), destination.into());
    let header = usize::from(data[0] & 0x0F) * 4;
    let length = usize::from(u16_at(data, 2)?);
    let fragment = u16_at(data, 6)?;
    let protocol = data[9];
    let offset = u32::from(fragment & 0x1FFF) * 8;
    let more = fragment & 0x2000 != 0;
    out.layer(
        "IPv4",
        data,
        header,
        || format!("{source} → {destination}"),
        || {
            vec![
                ("Source", source.to_string()),
                ("Destination", destination.to_string()),
                ("Time to live", data[8].to_string()),
                (
                    "Protocol",
                    format!("{protocol} {}", protocol_name(protocol))
                        .trim()
                        .into(),
                ),
                ("Total length", length.to_string()),
                ("DSCP", (data[1] >> 2).to_string()),
                ("ECN", (data[1] & 3).to_string()),
                (
                    "Identification",
                    hex(u16::from_be_bytes([data[4], data[5]])),
                ),
                (
                    "Don’t fragment",
                    if fragment & 0x4000 != 0 { "yes" } else { "no" }.into(),
                ),
                (
                    "Fragment",
                    if offset > 0 || more {
                        format!(
                            "at {offset}{}",
                            if more { ", more follow" } else { ", last" }
                        )
                    } else {
                        "no".into()
                    },
                ),
                (
                    "Header checksum",
                    hex(u16::from_be_bytes([data[10], data[11]])),
                ),
            ]
        },
    );
    if offset > 0 {
        out.info = format!("fragment at {offset}");
        return Some(());
    }
    let sent = length.checked_sub(header);
    transport(out, protocol, within(data, header, length)?, sent)
}

fn ip6(out: &mut Out, data: &[u8]) -> Option<()> {
    set(out, "IPv6", "");
    let (source, destination) = (ipv6(data, 8)?, ipv6(data, 24)?);
    addresses(out, source.into(), destination.into());
    let payload = usize::from(u16_at(data, 4)?);
    let length = 40 + payload;
    let mut next = data[6];
    out.layer(
        "IPv6",
        data,
        40,
        || format!("{source} → {destination}"),
        || {
            vec![
                ("Source", source.to_string()),
                ("Destination", destination.to_string()),
                ("Hop limit", data[7].to_string()),
                (
                    "Next header",
                    format!("{next} {}", protocol_name(next)).trim().into(),
                ),
                ("Payload length", payload.to_string()),
                (
                    "Traffic class",
                    (u16::from_be_bytes([data[0], data[1]]) >> 4 & 0xFF).to_string(),
                ),
            ]
        },
    );
    let mut at = 40;
    loop {
        match next {
            // Hop-by-hop, routing and destination options.
            0 | 43 | 60 => {
                next = *data.get(at)?;
                at += 8 + usize::from(*data.get(at + 1)?) * 8;
            }
            44 => {
                let offset = u16_at(data, at + 2)? & 0xFFF8;
                if offset > 0 {
                    out.info = format!("fragment at {offset}");
                    return Some(());
                }
                next = *data.get(at)?;
                at += 8;
            }
            _ => break,
        }
    }
    let sent = if payload == 0 {
        None
    } else {
        length.checked_sub(at)
    };
    transport(out, next, within(data, at, length)?, sent)
}

/// The bytes from `start` to the packet's own `length`: short Ethernet
/// frames are padded after it. (0, as sent before the network card fills it
/// in, means all of them.)
fn within(data: &[u8], start: usize, length: usize) -> Option<&[u8]> {
    let end = if length < start {
        data.len()
    } else {
        length.min(data.len())
    };
    data.get(start..end)
}

/// `sent` is how long the packet says `data` was, if it does.
fn transport(out: &mut Out, protocol: u8, data: &[u8], sent: Option<usize>) -> Option<()> {
    let sent = sent.unwrap_or(data.len());
    match protocol {
        1 => icmp(out, data),
        2 => {
            out.plain("IGMP", data, "multicast membership");
            Some(())
        }
        6 => tcp(out, data, sent),
        17 => udp(out, data, sent),
        58 => icmp6(out, data),
        _ => {
            match protocol_name(protocol) {
                "" => out.info = format!("protocol {protocol}, {sent} bytes"),
                name => out.plain(name, data, format!("{sent} bytes")),
            }
            Some(())
        }
    }
}

fn icmp(out: &mut Out, data: &[u8]) -> Option<()> {
    set(out, "ICMP", "");
    let (kind, code) = (*data.first()?, *data.get(1)?);
    out.info = match (kind, code) {
        (0 | 8, _) => format!(
            "echo {} id {} seq {}",
            if kind == 8 { "request" } else { "reply" },
            u16_at(data, 4)?,
            u16_at(data, 6)?
        ),
        (3, 0) => "network unreachable".into(),
        (3, 1) => "host unreachable".into(),
        (3, 3) => "port unreachable".into(),
        (3, 4) => format!("too big, needs fragmenting (MTU {})", u16_at(data, 6)?),
        (3, 9 | 10 | 13) => "blocked by an administrator".into(),
        (3, _) => format!("unreachable, code {code}"),
        (5, _) => format!("redirect to {}", ipv4(data, 4)?),
        (11, _) => "time to live exceeded".into(),
        _ => format!("type {kind}, code {code}"),
    };
    kind_and_code(out, "ICMP", data, kind, code);
    Some(())
}

fn kind_and_code(out: &mut Out, name: &'static str, data: &[u8], kind: u8, code: u8) {
    let info = out.info.clone();
    out.layer(
        name,
        data,
        data.len(),
        || info,
        || {
            let mut fields = vec![("Type", kind.to_string()), ("Code", code.to_string())];
            fields.extend(u16_at(data, 2).map(|sum| ("Checksum", hex(sum))));
            fields.push(("Data", format!("{} bytes", data.len().saturating_sub(8))));
            fields
        },
    );
}

fn icmp6(out: &mut Out, data: &[u8]) -> Option<()> {
    set(out, "ICMPv6", "");
    let (kind, code) = (*data.first()?, *data.get(1)?);
    out.info = match kind {
        1 => format!("unreachable, code {code}"),
        2 => format!("packet too big (MTU {})", u32_at(data, 4)?),
        3 => "hop limit exceeded".into(),
        128 | 129 => format!(
            "echo {} id {} seq {}",
            if kind == 128 { "request" } else { "reply" },
            u16_at(data, 4)?,
            u16_at(data, 6)?
        ),
        133 => "router solicitation".into(),
        134 => "router advertisement".into(),
        135 => format!("who has {}?", ipv6(data, 8)?),
        136 => format!("{} is here", ipv6(data, 8)?),
        130..=132 | 143 => "multicast membership".into(),
        _ => format!("type {kind}, code {code}"),
    };
    kind_and_code(out, "ICMPv6", data, kind, code);
    Some(())
}

/// The names of the TCP flags set, e.g. `SYN, ACK`.
fn flag_names(bits: u8) -> String {
    [
        (flag::SYN, "SYN"),
        (flag::FIN, "FIN"),
        (flag::RST, "RST"),
        (flag::PSH, "PSH"),
        (flag::ACK, "ACK"),
        (flag::URG, "URG"),
    ]
    .into_iter()
    .filter_map(|(bit, name)| (bits & bit != 0).then_some(name))
    .collect::<Vec<_>>()
    .join(", ")
}

fn tcp(out: &mut Out, data: &[u8], sent: usize) -> Option<()> {
    set(out, "TCP", "");
    let (from, to) = (u16_at(data, 0)?, u16_at(data, 2)?);
    out.info = format!("{from} → {to}");
    let (sequence, acknowledged) = (u32_at(data, 4)?, u32_at(data, 8)?);
    let header = usize::from(*data.get(12)? >> 4) * 4;
    let bits = *data.get(13)?;
    let window = u16_at(data, 14)?;
    let payload = data.get(header..).unwrap_or_default();
    let length = sent.saturating_sub(header);
    let start = out.offset(data) + header.min(data.len());
    out.facts.ports = Some(Ports {
        source: from,
        destination: to,
        data: start..start + payload.len(),
        length: length as u32,
        tcp: Some(Tcp {
            sequence,
            acknowledged,
            flags: bits,
            window,
        }),
    });
    let flags = flag_names(bits);
    out.info = format!("{from} → {to} [{flags}]");
    if bits & flag::ACK != 0 {
        out.info.push_str(&format!(" ack {acknowledged}"));
    }
    out.info.push_str(&format!(" win {window}"));
    if length > 0 {
        out.info.push_str(&format!(" len {length}"));
    }
    out.layer(
        "TCP",
        data,
        header,
        || format!("{from} → {to} [{flags}]"),
        || {
            let mut fields = vec![
                ("Source port", from.to_string()),
                ("Destination port", to.to_string()),
                ("Sequence number", sequence.to_string()),
                ("Acknowledgment number", acknowledged.to_string()),
                ("Header length", format!("{header} bytes")),
                ("Flags", format!("0x{bits:02x} ({flags})")),
                ("Window", window.to_string()),
            ];
            fields.extend(u16_at(data, 16).map(|sum| ("Checksum", hex(sum))));
            fields.extend(tcp_options(data.get(20..header).unwrap_or_default()));
            fields.push(("Data", format!("{length} bytes")));
            fields
        },
    );
    if payload.is_empty() {
        return Some(());
    }
    if let Some(info) = tls(payload) {
        application(out, "TLS", payload, &format!("{from} → {to}"), info);
        out.tls_fields(payload);
    } else if let Some(line) = http(payload) {
        application(out, "HTTP", payload, "", line);
        out.http_fields(payload);
    } else if from == 53 || to == 53 {
        // Over TCP a message starts with its length.
        if let Some(message) = payload.get(2..)
            && let Some(info) = dns(message)
        {
            application(out, "DNS", message, "", info);
            out.dns_fields(message);
        }
    } else if let Some(name) = tcp_name(from).or_else(|| tcp_name(to)) {
        let ports = format!("{from} → {to}");
        let text = match name {
            // Commands and answers are lines of text.
            "FTP" | "SMTP" | "SIP" | "Telnet" => first_line(payload, 120),
            _ => format!("{length} bytes"),
        };
        application(out, name, payload, &ports, text);
    }
    Some(())
}

fn tcp_options(data: &[u8]) -> Vec<(&'static str, String)> {
    let mut fields = Vec::new();
    let mut at = 0;
    while let Some(&kind) = data.get(at) {
        match kind {
            0 => break,
            1 => {
                at += 1;
                continue;
            }
            _ => {}
        }
        let length = usize::from(data.get(at + 1).copied().unwrap_or(0));
        if length < 2 {
            break;
        }
        match kind {
            2 => fields.extend(
                u16_at(data, at + 2).map(|size| ("Maximum segment size", size.to_string())),
            ),
            3 => fields.extend(
                data.get(at + 2)
                    .map(|shift| ("Window scale", format!("× {}", 1u32 << (shift & 15)))),
            ),
            4 => fields.push(("Selective ACK", "allowed".into())),
            _ => {}
        }
        at += length;
    }
    fields
}

fn application(out: &mut Out, protocol: &'static str, part: &[u8], ports: &str, info: String) {
    out.protocol = protocol.into();
    out.info = if ports.is_empty() {
        info.clone()
    } else {
        format!("{ports} {info}")
    };
    out.layer(protocol, part, part.len(), || info, Vec::new);
}

impl Out {
    /// Adds fields to the innermost layer.
    fn more(&mut self, fields: impl FnOnce() -> Vec<(String, String)>) {
        if self.layers
            && let Some(layer) = self.decoded.layers.last_mut()
        {
            layer.fields.extend(fields());
        }
    }

    fn http_fields(&mut self, data: &[u8]) {
        self.more(|| {
            String::from_utf8_lossy(data)
                .split("\r\n")
                .skip(1)
                .take_while(|line| !line.is_empty())
                .take(50)
                .filter_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    Some((name.trim().to_string(), value.trim().to_string()))
                })
                .collect()
        });
    }

    fn tls_fields(&mut self, data: &[u8]) {
        self.more(|| {
            let mut fields = Vec::new();
            if let (Some(kind), Some(version)) = (data.first(), u16_at(data, 1)) {
                let kind = match kind {
                    20 => "change cipher spec",
                    21 => "alert",
                    22 => "handshake",
                    _ => "application data (encrypted)",
                };
                fields.push(("Record".to_string(), kind.to_string()));
                fields.push(("Record version".to_string(), tls_version(version)));
            }
            fields.extend(u16_at(data, 3).map(|n| ("Record length".into(), n.to_string())));
            if data.first() == Some(&22) && data.get(5) == Some(&1) {
                fields.extend(server_name(data).map(|name| ("Server name".into(), name)));
            }
            fields
        });
    }

    fn dns_fields(&mut self, data: &[u8]) {
        self.more(|| {
            let mut fields = Vec::new();
            fields.extend(u16_at(data, 0).map(|id| ("Transaction".to_string(), hex(id))));
            let (Some(questions), Some(answers)) = (u16_at(data, 4), u16_at(data, 6)) else {
                return fields;
            };
            let mut at = 12;
            for _ in 0..questions.min(20) {
                let Some((name, end)) = dns_name(data, at) else {
                    return fields;
                };
                let Some(kind) = u16_at(data, end) else {
                    return fields;
                };
                fields.push(("Question".into(), format!("{} {name}", record_type(kind))));
                at = end + 4;
            }
            for _ in 0..answers.min(50) {
                let (Some((name, end)), Some((value, next))) =
                    (dns_name(data, at), dns_answer(data, at))
                else {
                    return fields;
                };
                let lives = u32_at(data, end + 4).unwrap_or(0);
                fields.push(("Answer".into(), format!("{name}: {value}, for {lives} s")));
                at = next;
            }
            fields
        });
    }

    fn dhcp_fields(&mut self, data: &[u8]) {
        self.more(|| {
            let mut fields = Vec::new();
            let mut add = |name: &str, value: String| fields.push((name.to_string(), value));
            if let Some(id) = u32_at(data, 4) {
                add("Transaction", format!("0x{id:08x}"));
            }
            for (name, at) in [("Offered address", 16), ("Relay agent", 24)] {
                if let Some(address) = ipv4(data, at).filter(|a| !a.is_unspecified()) {
                    add(name, address.to_string());
                }
            }
            for (option, value) in dhcp_options(data) {
                let addresses = || {
                    value
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .filter_map(|a| ipv4(a, 0))
                        .map(|a| a.to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                let seconds = || u32_at(value, 0).map_or(String::new(), |s| format!("{s} s"));
                match option {
                    1 => add("Subnet mask", addresses()),
                    3 => add("Router", addresses()),
                    6 => add("DNS servers", addresses()),
                    12 => add("Host name", first_line(value, 255)),
                    15 => add("Domain", first_line(value, 255)),
                    50 => add("Requested address", addresses()),
                    51 => add("Lease time", seconds()),
                    54 => add("DHCP server", addresses()),
                    60 => add("Vendor class", first_line(value, 255)),
                    66 => add("Boot server", first_line(value, 255)),
                    67 => add("Boot file", first_line(value, 255)),
                    82 => add("Relay information", format!("{} bytes", value.len())),
                    _ => {}
                }
            }
            fields
        });
    }
}

fn tls_version(version: u16) -> String {
    match version {
        0x0300 => "SSL 3.0".into(),
        0x0301 => "TLS 1.0".into(),
        0x0302 => "TLS 1.1".into(),
        0x0303 => "TLS 1.2 (or 1.3)".into(),
        0x0304 => "TLS 1.3".into(),
        _ => hex(version),
    }
}

/// Protocols on TCP told by their port, checked after those told by their
/// contents.
const TCP_PORTS: [(u16, &str); 13] = [
    (21, "FTP"),
    (22, "SSH"),
    (23, "Telnet"),
    (25, "SMTP"),
    (179, "BGP"),
    (389, "LDAP"),
    (445, "SMB"),
    (587, "SMTP"),
    (1433, "SQL"),
    (1883, "MQTT"),
    (3389, "RDP"),
    (5060, "SIP"),
    (5201, "iperf3"),
];

const UDP_PORTS: [(u16, &str); 18] = [
    (69, "TFTP"),
    (123, "NTP"),
    (137, "NetBIOS"),
    (138, "NetBIOS"),
    (161, "SNMP"),
    (162, "SNMP"),
    (500, "IKE"),
    (546, "DHCPv6"),
    (547, "DHCPv6"),
    (1812, "RADIUS"),
    (1813, "RADIUS"),
    (4500, "IPsec"),
    (4789, "VXLAN"),
    (5060, "SIP"),
    (5246, "CAPWAP"),
    (5247, "CAPWAP"),
    (5678, "MNDP"),
    (51820, "WireGuard"),
];

/// Whether `word` names a protocol packets are shown as, in any case.
pub(super) fn is_protocol(word: &str) -> bool {
    const OTHERS: [&str; 32] = [
        "Ethernet", "VLAN", "ARP", "IPv4", "IPv6", "ICMP", "ICMPv6", "IGMP", "TCP", "UDP", "GRE",
        "ESP", "AH", "EIGRP", "OSPF", "VRRP", "SCTP", "EAPOL", "LLDP", "CDP", "STP", "LLC",
        "PPPoE", "DNS", "mDNS", "LLMNR", "DHCP", "TLS", "HTTP", "QUIC", "Syslog", "SSDP",
    ];
    OTHERS
        .into_iter()
        .chain(TCP_PORTS.iter().map(|(_, name)| *name))
        .chain(UDP_PORTS.iter().map(|(_, name)| *name))
        .any(|name| name.eq_ignore_ascii_case(word))
}

fn tcp_name(port: u16) -> Option<&'static str> {
    TCP_PORTS
        .iter()
        .find(|(known, _)| *known == port)
        .map(|(_, name)| *name)
}

fn udp(out: &mut Out, data: &[u8], sent: usize) -> Option<()> {
    set(out, "UDP", "");
    let (from, to) = (u16_at(data, 0)?, u16_at(data, 2)?);
    let payload = data.get(8..)?;
    let length = sent.saturating_sub(8);
    let start = out.offset(payload);
    out.facts.ports = Some(Ports {
        source: from,
        destination: to,
        data: start..start + payload.len(),
        length: length as u32,
        tcp: None,
    });
    out.info = format!("{from} → {to} len {length}");
    out.layer(
        "UDP",
        data,
        8,
        || format!("{from} → {to}"),
        || {
            vec![
                ("Source port", from.to_string()),
                ("Destination port", to.to_string()),
                ("Checksum", hex(u16::from_be_bytes([data[6], data[7]]))),
                ("Data", format!("{length} bytes")),
            ]
        },
    );
    let on = |port: u16| from == port || to == port;
    let ports = format!("{from} → {to}");
    if on(53) || on(5353) || on(5355) {
        if let Some(info) = dns(payload) {
            let name = if on(5353) {
                "mDNS"
            } else if on(5355) {
                "LLMNR"
            } else {
                "DNS"
            };
            application(out, name, payload, "", info);
            out.dns_fields(payload);
        }
    } else if on(67) || on(68) {
        if let Some(info) = dhcp(payload) {
            application(out, "DHCP", payload, "", info);
            out.dhcp_fields(payload);
        }
    } else if on(443) {
        application(out, "QUIC", payload, &ports, format!("len {length}"));
    } else if on(514) {
        application(out, "Syslog", payload, "", first_line(payload, 100));
    } else if on(1900) {
        application(out, "SSDP", payload, "", first_line(payload, 100));
        out.http_fields(payload);
    } else if let Some((_, name)) = UDP_PORTS.iter().find(|(port, _)| on(*port)) {
        application(out, name, payload, &ports, format!("len {length}"));
    }
    Some(())
}

/// The first line of text, made safe to show, up to `most` characters.
fn first_line(data: &[u8], most: usize) -> String {
    data.iter()
        .take_while(|&&b| b != b'\r' && b != b'\n')
        .take(most)
        .map(|&b| {
            if b.is_ascii_graphic() || b == b' ' {
                char::from(b)
            } else {
                '.'
            }
        })
        .collect()
}

fn http(data: &[u8]) -> Option<String> {
    const STARTS: [&[u8]; 9] = [
        b"GET ",
        b"POST ",
        b"PUT ",
        b"HEAD ",
        b"DELETE ",
        b"OPTIONS ",
        b"PATCH ",
        b"CONNECT ",
        b"HTTP/1.",
    ];
    STARTS
        .iter()
        .any(|start| data.starts_with(start))
        .then(|| first_line(data, 160))
}

fn tls(data: &[u8]) -> Option<String> {
    let kind = *data.first()?;
    if data.get(1) != Some(&3) || *data.get(2)? > 4 {
        return None;
    }
    Some(match kind {
        20 => "change cipher".into(),
        21 => "alert".into(),
        22 => match data.get(5) {
            Some(1) => match server_name(data) {
                Some(name) => format!("client hello for {name}"),
                None => "client hello".into(),
            },
            Some(2) => "server hello".into(),
            _ => "handshake".into(),
        },
        23 => "application data".into(),
        _ => return None,
    })
}

/// The server a TLS client hello asks for (its SNI extension).
fn server_name(record: &[u8]) -> Option<String> {
    // Record 5, handshake 4, version 2, random 32.
    let mut at = 43;
    at += 1 + usize::from(*record.get(at)?); // session id
    at += 2 + usize::from(u16_at(record, at)?); // ciphers
    at += 1 + usize::from(*record.get(at)?); // compression
    at += 2; // length of the extensions
    loop {
        let kind = u16_at(record, at)?;
        let length = usize::from(u16_at(record, at + 2)?);
        if kind == 0 {
            // List length 2, type 1, name length 2.
            let name_length = usize::from(u16_at(record, at + 7)?);
            let name = record.get(at + 9..at + 9 + name_length)?;
            return Some(first_line(name, 253)).filter(|name| !name.is_empty());
        }
        at += 4 + length;
    }
}

fn dns(data: &[u8]) -> Option<String> {
    let flags = u16_at(data, 2)?;
    let (questions, answers) = (u16_at(data, 4)?, u16_at(data, 6)?);
    let response = flags & 0x8000 != 0;
    let mut at = 12;
    let mut asked = String::new();
    if questions > 0 {
        let (name, end) = dns_name(data, at)?;
        asked = format!("{} {name}", record_type(u16_at(data, end)?));
        at = end + 4;
        for _ in 1..questions {
            at = dns_name(data, at)?.1 + 4;
        }
    }
    if !response {
        return Some(format!("query {asked}"));
    }
    let mut info = String::from("answer");
    if !asked.is_empty() {
        info.push_str(&format!(" {asked}"));
    }
    match flags & 0x000F {
        0 => {}
        2 => info.push_str(": server failure"),
        3 => info.push_str(": no such name"),
        5 => info.push_str(": refused"),
        code => info.push_str(&format!(": error {code}")),
    }
    let mut found = Vec::new();
    for _ in 0..answers.min(20) {
        let Some((value, next)) = dns_answer(data, at) else {
            break;
        };
        found.push(value);
        at = next;
    }
    if !found.is_empty() {
        let more = found.len().saturating_sub(3);
        found.truncate(3);
        info.push_str(&format!(": {}", found.join(", ")));
        if more > 0 {
            info.push_str(&format!(" and {more} more"));
        }
    }
    Some(info)
}

/// One answer's value, and where the next one starts.
fn dns_answer(data: &[u8], at: usize) -> Option<(String, usize)> {
    let (_, at) = dns_name(data, at)?;
    let kind = u16_at(data, at)?;
    let length = usize::from(u16_at(data, at + 8)?);
    let start = at + 10;
    let value = match (kind, length) {
        (1, 4) => ipv4(data, start)?.to_string(),
        (28, 16) => ipv6(data, start)?.to_string(),
        (2 | 5 | 12, _) => format!("{} {}", record_type(kind), dns_name(data, start)?.0),
        _ => record_type(kind),
    };
    Some((value, start + length))
}

fn record_type(kind: u16) -> String {
    match kind {
        1 => "A".into(),
        2 => "NS".into(),
        5 => "CNAME".into(),
        6 => "SOA".into(),
        12 => "PTR".into(),
        15 => "MX".into(),
        16 => "TXT".into(),
        28 => "AAAA".into(),
        33 => "SRV".into(),
        65 => "HTTPS".into(),
        255 => "ANY".into(),
        _ => format!("type {kind}"),
    }
}

/// A name at `at`, following pointers, and where what comes after it starts.
fn dns_name(data: &[u8], mut at: usize) -> Option<(String, usize)> {
    let mut name = String::new();
    let mut end = None;
    // A name has at most 127 labels; more means pointers in a circle.
    for _ in 0..128 {
        let length = *data.get(at)?;
        match length {
            0 => {
                if name.is_empty() {
                    name.push('.');
                }
                return Some((name, end.unwrap_or(at + 1)));
            }
            0xC0.. => {
                end.get_or_insert(at + 2);
                at = usize::from(u16_at(data, at)? & 0x3FFF);
            }
            _ => {
                let label = data.get(at + 1..at + 1 + usize::from(length))?;
                if !name.is_empty() {
                    name.push('.');
                }
                name.push_str(&first_line(label, 63));
                at += 1 + usize::from(length);
            }
        }
    }
    None
}

/// The options of a DHCP message, as far as they can be read.
fn dhcp_options(data: &[u8]) -> Vec<(u8, &[u8])> {
    let mut options = Vec::new();
    let mut at = 240;
    while let Some(&option) = data.get(at) {
        match option {
            0 => {
                at += 1;
                continue;
            }
            255 => break,
            _ => {}
        }
        let Some(&length) = data.get(at + 1) else {
            break;
        };
        let Some(value) = data.get(at + 2..at + 2 + usize::from(length)) else {
            break;
        };
        options.push((option, value));
        at += 2 + usize::from(length);
    }
    options
}

fn dhcp(data: &[u8]) -> Option<String> {
    if data.get(236..240)? != [99, 130, 83, 99] {
        return None;
    }
    let client = mac(data.get(28..34)?);
    let offered = ipv4(data, 16)?;
    let options = dhcp_options(data);
    let option = |number: u8| {
        options
            .iter()
            .find(|(option, _)| *option == number)
            .map(|(_, value)| *value)
    };
    let kind = option(53).and_then(|v| v.first()).copied().unwrap_or(0);
    let requested = option(50).and_then(|v| ipv4(v, 0));
    let name = match kind {
        1 => "discover",
        2 => "offer",
        3 => "request",
        4 => "decline",
        5 => "ack",
        6 => "nak",
        7 => "release",
        8 => "inform",
        _ => "message",
    };
    Some(match (kind, requested) {
        (2 | 5, _) if !offered.is_unspecified() => format!("{name} {offered} to {client}"),
        (3, Some(address)) => format!("{name} {address} from {client}"),
        _ => format!("{name} from {client}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOSTS: [u8; 12] = [
        0x00, 0x1B, 0x54, 0xAA, 0xBB, 0x8C, 0x3C, 0x7C, 0x3F, 0x11, 0x22, 0x33,
    ];

    fn frame(kind: u16, payload: &[u8]) -> Vec<u8> {
        [&HOSTS[..], &kind.to_be_bytes(), payload].concat()
    }

    fn ip4_packet(protocol: u8, payload: &[u8]) -> Vec<u8> {
        let mut packet = vec![0x45, 0];
        packet.extend((20 + payload.len() as u16).to_be_bytes());
        packet.extend([0, 1, 0x40, 0, 64, protocol, 0, 0]);
        packet.extend([192, 168, 50, 23, 192, 168, 50, 1]);
        packet.extend(payload);
        packet
    }

    fn udp_packet(from: u16, to: u16, payload: &[u8]) -> Vec<u8> {
        let mut data = Vec::new();
        data.extend(from.to_be_bytes());
        data.extend(to.to_be_bytes());
        data.extend((8 + payload.len() as u16).to_be_bytes());
        data.extend([0, 0]);
        data.extend(payload);
        frame(0x0800, &ip4_packet(17, &data))
    }

    fn tcp_packet(from: u16, to: u16, flags: u8, payload: &[u8]) -> Vec<u8> {
        let mut data = Vec::new();
        data.extend(from.to_be_bytes());
        data.extend(to.to_be_bytes());
        data.extend([0, 0, 0, 9, 0, 0, 0, 7, 0x50, flags, 0xFA, 0xF0, 0, 0, 0, 0]);
        data.extend(payload);
        frame(0x0800, &ip4_packet(6, &data))
    }

    fn dns_question() -> Vec<u8> {
        let mut data = vec![0, 1, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        data.extend(b"\x07example\x03com\x00\x00\x01\x00\x01");
        data
    }

    fn line(data: &[u8]) -> (String, String) {
        let decoded = decode(link::ETHERNET, data);
        (decoded.protocol, decoded.info)
    }

    fn is(data: &[u8], protocol: &str, info: &str) {
        assert_eq!(line(data), (protocol.into(), info.into()));
    }

    #[test]
    fn a_tcp_connection_being_opened() {
        let decoded = decode(link::ETHERNET, &tcp_packet(51514, 443, 0x02, &[]));
        assert_eq!(decoded.source, "192.168.50.23");
        assert_eq!(decoded.destination, "192.168.50.1");
        assert_eq!(decoded.protocol, "TCP");
        assert_eq!(decoded.info, "51514 → 443 [SYN] win 64240");
        assert!(decoded.layers.is_empty(), "only when asked for");
        let ports = decoded.facts.ports.unwrap();
        assert_eq!(
            (ports.source, ports.destination, ports.length),
            (51514, 443, 0)
        );
        assert_eq!(ports.tcp.unwrap().sequence, 9);
        assert_eq!(decoded.facts.protocols, ["Ethernet", "IPv4", "TCP"]);
    }

    #[test]
    fn layers_have_their_fields_and_bytes() {
        let packet = tcp_packet(
            51514,
            80,
            0x18,
            b"GET / HTTP/1.1\r\nHost: lab.lan\r\n\r\nbody",
        );
        let layers = dissect(link::ETHERNET, &packet).layers;
        let places: Vec<_> = layers
            .iter()
            .map(|l| (l.name.as_str(), l.start, l.length))
            .collect();
        assert_eq!(
            places,
            [
                ("Ethernet", 0, 14),
                ("IPv4", 14, 20),
                ("TCP", 34, 20),
                ("HTTP", 54, 37)
            ]
        );
        let field = |layer: usize, name: &str| {
            layers[layer]
                .fields
                .iter()
                .find(|(field, _)| field == name)
                .map(|(_, value)| value.as_str())
        };
        assert_eq!(
            field(0, "Destination"),
            Some("00:1b:54:aa:bb:8c (Cisco Systems, Inc)")
        );
        assert_eq!(field(1, "Time to live"), Some("64"));
        assert_eq!(field(2, "Flags"), Some("0x18 (PSH, ACK)"));
        assert_eq!(field(3, "Host"), Some("lab.lan"));
        assert_eq!(layers[3].fields.len(), 1, "the body is no field");
    }

    #[test]
    fn data_that_was_cut_still_counts_whole() {
        let packet = tcp_packet(51514, 9000, 0x18, &[7; 100]);
        let ports = decode(link::ETHERNET, &packet[..64]).facts.ports.unwrap();
        assert_eq!(ports.length, 100);
        assert_eq!(ports.data, 54..64);
    }

    #[test]
    fn padding_after_a_short_packet_is_not_its_data() {
        let mut padded = tcp_packet(51514, 8080, 0x10, &[]);
        padded.extend([0; 6]);
        is(&padded, "TCP", "51514 → 8080 [ACK] ack 7 win 64240");
    }

    #[test]
    fn dns_questions_and_answers() {
        is(
            &udp_packet(50000, 53, &dns_question()),
            "DNS",
            "query A example.com",
        );

        let mut answer = dns_question();
        answer[2] = 0x81;
        answer[7] = 1;
        answer.extend([0xC0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 93, 184, 216, 34]);
        is(
            &udp_packet(53, 50000, &answer),
            "DNS",
            "answer A example.com: 93.184.216.34",
        );

        let mut none = dns_question();
        none[2] = 0x81;
        none[3] = 0x83;
        is(
            &udp_packet(53, 50000, &none),
            "DNS",
            "answer A example.com: no such name",
        );
    }

    #[test]
    fn dns_pointers_in_a_circle_end() {
        let mut data = vec![0, 1, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        data.extend([0xC0, 12, 0, 1, 0, 1]);
        is(&udp_packet(50000, 53, &data), "UDP", "50000 → 53 len 18");
    }

    #[test]
    fn dhcp_shows_the_step_and_the_client() {
        let mut data = vec![0; 240];
        data[16..20].copy_from_slice(&[192, 168, 50, 60]);
        data[28..34].copy_from_slice(&HOSTS[6..]);
        data[236..240].copy_from_slice(&[99, 130, 83, 99]);
        data.extend([53, 1, 2, 255]);
        is(
            &udp_packet(67, 68, &data),
            "DHCP",
            "offer 192.168.50.60 to 3c:7c:3f:11:22:33",
        );
    }

    #[test]
    fn a_tls_client_hello_names_the_server() {
        let mut hello = vec![22, 3, 1, 0, 0, 1, 0, 0, 0, 3, 3];
        hello.extend([0; 32]);
        hello.extend([0, 0, 2, 0x13, 0x01, 1, 0]); // no session, one cipher
        hello.extend([0, 20, 0, 10, 0, 0]); // extensions, an empty one
        hello.extend([0, 0, 0, 12, 0, 10, 0, 0, 7]);
        hello.extend(b"lab.lan");
        is(
            &tcp_packet(51514, 443, 0x18, &hello),
            "TLS",
            "51514 → 443 client hello for lab.lan",
        );
    }

    #[test]
    fn http_shows_its_first_line() {
        is(
            &tcp_packet(51514, 80, 0x18, b"GET /status HTTP/1.1\r\nHost: x\r\n"),
            "HTTP",
            "GET /status HTTP/1.1",
        );
    }

    #[test]
    fn a_vlan_tag_is_a_layer() {
        let mut data = HOSTS.to_vec();
        data.extend([0x81, 0x00, 0x60, 20, 0x08, 0x06]);
        data.extend([0, 1, 8, 0, 6, 4, 0, 1]);
        data.extend(&HOSTS[6..]);
        data.extend([192, 168, 50, 23, 0, 0, 0, 0, 0, 0, 192, 168, 50, 1]);
        let decoded = decode(link::ETHERNET, &data);
        assert_eq!(decoded.facts.vlan, Some(20));
        assert_eq!(decoded.protocol, "ARP");
        assert_eq!(decoded.info, "who has 192.168.50.1? tell 192.168.50.23");
    }

    #[test]
    fn ping_over_ipv4_and_ipv6() {
        is(
            &frame(0x0800, &ip4_packet(1, &[8, 0, 0, 0, 0, 1, 0, 5])),
            "ICMP",
            "echo request id 1 seq 5",
        );
        let mut packet = vec![0x60, 0, 0, 0, 0, 8, 58, 64];
        packet.extend("fe80::1".parse::<Ipv6Addr>().unwrap().octets());
        packet.extend("ff02::1".parse::<Ipv6Addr>().unwrap().octets());
        packet.extend([129, 0, 0, 0, 0, 1, 0, 5]);
        let decoded = decode(link::ETHERNET, &frame(0x86DD, &packet));
        assert_eq!(decoded.info, "echo reply id 1 seq 5");
        assert_eq!(decoded.source, "fe80::1");
    }

    #[test]
    fn neighbors_and_spanning_tree() {
        is(&frame(0x88CC, &[2]), "LLDP", "neighbor announcement");
        let heard: String = include_str!("../neighbors/fixtures/lldp-cisco-2960x.hex")
            .split_whitespace()
            .collect();
        let heard: Vec<u8> = (0..heard.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&heard[i..i + 2], 16).unwrap())
            .collect();
        is(&heard, "LLDP", "core-sw-01 port Gi1/0/12");
        is(
            &frame(38, &[0x42, 0x42, 3, 0, 0, 0, 0, 0]),
            "STP",
            "spanning tree",
        );
        is(
            &frame(100, &[0xAA, 0xAA, 3, 0, 0, 0x0C, 0x20, 0]),
            "CDP",
            "neighbor announcement",
        );
    }

    #[test]
    fn loopback_and_vpn_adapters_have_no_ethernet_header() {
        let packet = ip4_packet(1, &[8, 0, 0, 0, 0, 1, 0, 5]);
        assert_eq!(decode(link::RAW, &packet).protocol, "ICMP");
        let loopback = [&[2, 0, 0, 0][..], &packet].concat();
        assert_eq!(decode(link::NULL, &loopback).protocol, "ICMP");
    }

    #[test]
    fn a_packet_cut_anywhere_never_fails() {
        let mut hello = vec![22, 3, 1, 0, 0, 1];
        hello.extend([255; 80]);
        for whole in [
            tcp_packet(51514, 443, 0x18, &hello),
            udp_packet(50000, 53, &dns_question()),
            udp_packet(67, 68, &[99; 260]),
            frame(0x86DD, &[0x60; 60]),
            frame(0x0806, &[0; 28]),
        ] {
            for length in 0..whole.len() {
                for link in [link::ETHERNET, link::RAW, link::NULL, 105] {
                    assert!(!dissect(link, &whole[..length]).protocol.is_empty());
                }
            }
        }
    }
}
