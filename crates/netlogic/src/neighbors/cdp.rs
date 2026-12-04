//! CDP (Cisco Discovery Protocol, version 1 and 2): decoding.

use std::net::{IpAddr, Ipv4Addr};

use super::{Announcement, Protocol, ethernet, short_port, text};

/// Where Cisco devices send CDP.
pub const MULTICAST: [u8; 6] = [0x01, 0x00, 0x0C, 0xCC, 0xCC, 0xCC];
/// 802.2 LLC and SNAP with Cisco's OUI and CDP's protocol ID.
const SNAP: [u8; 8] = [0xAA, 0xAA, 0x03, 0x00, 0x00, 0x0C, 0x20, 0x00];

/// Decodes a CDP frame.
pub fn decode(frame: &[u8]) -> Option<Announcement> {
    let (destination, source, length, payload) = ethernet(frame)?;
    if destination != MULTICAST || length > 1500 || !payload.starts_with(&SNAP) {
        return None;
    }
    decode_body(Protocol::Cdp, source, payload.get(SNAP.len()..)?)
}

/// CDP's version, time to live, checksum and fields, which FDP shares.
pub(super) fn decode_body(protocol: Protocol, source: [u8; 6], cdp: &[u8]) -> Option<Announcement> {
    let (&_version, rest) = cdp.split_first()?;
    let mut a = Announcement {
        protocol,
        source,
        ttl: u16::from(*rest.first()?),
        ..Default::default()
    };
    let mut at = 4;
    while at + 4 <= cdp.len() {
        let kind = u16::from_be_bytes([cdp[at], cdp[at + 1]]);
        let length = usize::from(u16::from_be_bytes([cdp[at + 2], cdp[at + 3]]));
        if length < 4 {
            return None;
        }
        let value = cdp.get(at + 4..at + length)?;
        at += length;
        match kind {
            0x0001 => a.name = text(value),
            0x0002 | 0x0016 => {
                for address in addresses(value) {
                    if !a.management.contains(&address) {
                        a.management.push(address);
                    }
                }
            }
            0x0003 => {
                a.port_description = text(value);
                a.port = a.port_description.as_deref().map(short_port);
            }
            // FDP names its capabilities.
            0x0004 if protocol == Protocol::Fdp => {
                a.capabilities = match text(value).as_deref() {
                    Some("Router") => vec!["Router"],
                    Some("Switch") => vec!["Switch"],
                    Some("Router, Switch") | Some("Switch, Router") => vec!["Switch", "Router"],
                    _ => Vec::new(),
                };
            }
            0x0004 if value.len() >= 4 => {
                a.capabilities =
                    capabilities(u32::from_be_bytes([value[0], value[1], value[2], value[3]]));
            }
            0x0005 => a.software = text(value).map(|s| super::short_software(&s)),
            0x0006 => a.platform = text(value),
            0x000A if value.len() >= 2 => {
                a.native_vlan = Some(u16::from_be_bytes([value[0], value[1]]));
            }
            0x000B if !value.is_empty() => a.full_duplex = Some(value[0] == 1),
            0x000E if value.len() >= 3 => {
                a.voice_vlan = Some(u16::from_be_bytes([value[1], value[2]]));
            }
            0x0010 if value.len() >= 2 => {
                let milliwatts = u16::from_be_bytes([value[0], value[1]]);
                a.poe
                    .get_or_insert(format!("{} W used", watts(u32::from(milliwatts))));
            }
            0x001A if value.len() >= 8 => {
                let available = u32::from_be_bytes([value[4], value[5], value[6], value[7]]);
                a.poe = Some(format!("{} W available", watts(available)));
            }
            _ => {}
        }
    }
    Some(a)
}

/// Addresses in CDP's list: a count, then for each a protocol (NLPID 0xCC
/// is IPv4) and the address.
fn addresses(value: &[u8]) -> Vec<IpAddr> {
    let mut found = Vec::new();
    let Some(count) = value.get(..4) else {
        return found;
    };
    let count = u32::from_be_bytes([count[0], count[1], count[2], count[3]]);
    let mut at = 4;
    for _ in 0..count.min(16) {
        let Some(&protocol_length) = value.get(at + 1) else {
            break;
        };
        let protocol_length = usize::from(protocol_length);
        let protocol = value.get(at + 2..at + 2 + protocol_length).unwrap_or(&[]);
        let at_length = at + 2 + protocol_length;
        let Some(length) = value.get(at_length..at_length + 2) else {
            break;
        };
        let length = usize::from(u16::from_be_bytes([length[0], length[1]]));
        let Some(address) = value.get(at_length + 2..at_length + 2 + length) else {
            break;
        };
        if protocol == [0xCC] && length == 4 {
            found.push(IpAddr::V4(Ipv4Addr::new(
                address[0], address[1], address[2], address[3],
            )));
        }
        at = at_length + 2 + length;
    }
    found
}

fn capabilities(bits: u32) -> Vec<&'static str> {
    const NAMES: [(u32, &str); 8] = [
        (0x08, "Switch"),
        (0x01, "Router"),
        (0x02, "Bridge"),
        (0x80, "Phone"),
        (0x10, "Host"),
        (0x20, "IGMP"),
        (0x40, "Repeater"),
        (0x400, "Two-port relay"),
    ];
    NAMES
        .into_iter()
        .filter(|(bit, _)| bits & bit != 0)
        .map(|(_, name)| name)
        .collect()
}

/// Milliwatts as watts with one decimal.
fn watts(milliwatts: u32) -> String {
    format!("{}.{}", milliwatts / 1000, (milliwatts % 1000) / 100)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::neighbors::fixture;

    #[test]
    fn a_cisco_switch_announcement_decodes_to_its_details() {
        let a = decode(&fixture(include_str!("fixtures/cdp-cisco-2960x.hex"))).unwrap();

        assert_eq!(a.protocol, Protocol::Cdp);
        assert_eq!(a.name.as_deref(), Some("core-sw-01.lab.local"));
        assert_eq!(a.port.as_deref(), Some("Gi1/0/12"));
        assert_eq!(a.port_description.as_deref(), Some("GigabitEthernet1/0/12"));
        assert_eq!(a.ttl, 180);
        assert_eq!(a.management, [IpAddr::from([192, 168, 50, 2])]);
        assert_eq!(a.native_vlan, Some(50));
        assert_eq!(a.voice_vlan, Some(150));
        assert_eq!(a.capabilities, ["Switch", "IGMP"]);
        assert_eq!(a.full_duplex, Some(true));
        assert_eq!(a.platform.as_deref(), Some("cisco WS-C2960X-48FPD-L"));
        assert_eq!(a.software.as_deref(), Some("IOS 15.2(7)E8"));
        assert_eq!(a.poe.as_deref(), Some("15.4 W available"));
    }

    #[test]
    fn an_ip_phone_announcement_decodes() {
        let a = decode(&fixture(include_str!("fixtures/cdp-ip-phone.hex"))).unwrap();

        assert_eq!(a.name.as_deref(), Some("SEP001122334455"));
        assert_eq!(a.port.as_deref(), Some("Port 1"));
        assert_eq!(a.capabilities, ["Phone", "Host", "Two-port relay"]);
        assert_eq!(a.platform.as_deref(), Some("Cisco IP Phone 8841"));
        assert_eq!(a.software.as_deref(), Some("sip88xx.14-1-1-0001-125"));
        assert!(a.management.is_empty());
    }

    #[test]
    fn other_frames_and_cut_announcements_are_not_cdp() {
        let frame = fixture(include_str!("fixtures/cdp-cisco-2960x.hex"));
        assert_eq!(
            decode(&fixture(include_str!("fixtures/lldp-cisco-2960x.hex"))),
            None
        );
        // A cut frame still decodes what it holds, or nothing.
        assert!(decode(&frame[..30]).is_none_or(|a| a.name.is_none()));
    }
}
