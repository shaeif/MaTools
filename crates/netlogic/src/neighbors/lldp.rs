//! LLDP (IEEE 802.1AB): decoding, with the 802.1, 802.3 and LLDP-MED
//! extensions technicians look at.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use super::{Announcement, Protocol, ethernet, mac_text, short_port, short_software, text};

pub const ETHER_TYPE: u16 = 0x88CC;
/// Nearest bridge, the address switches send to and listen on.
pub const NEAREST_BRIDGE: [u8; 6] = [0x01, 0x80, 0xC2, 0x00, 0x00, 0x0E];

const IEEE_8021: [u8; 3] = [0x00, 0x80, 0xC2];
const IEEE_8023: [u8; 3] = [0x00, 0x12, 0x0F];
const MED: [u8; 3] = [0x00, 0x12, 0xBB];

/// Decodes an LLDP frame.
pub fn decode(frame: &[u8]) -> Option<Announcement> {
    let (_, source, kind, payload) = ethernet(frame)?;
    if kind != ETHER_TYPE {
        return None;
    }
    let mut a = Announcement {
        protocol: Protocol::Lldp,
        source,
        ..Default::default()
    };
    let mut ttl = None;
    let mut port_id = None;
    let mut model = None;
    let mut software_revision = None;
    let mut description = None;
    let mut at = 0;
    while at + 2 <= payload.len() {
        let header = u16::from_be_bytes([payload[at], payload[at + 1]]);
        let (kind, length) = (header >> 9, usize::from(header & 0x01FF));
        let value = payload.get(at + 2..at + 2 + length)?;
        at += 2 + length;
        match kind {
            0 => break,
            1 => a.chassis = id(value, false),
            2 => port_id = id(value, true),
            3 if value.len() >= 2 => ttl = Some(u16::from_be_bytes([value[0], value[1]])),
            4 => a.port_description = text(value),
            5 => a.name = text(value),
            6 => description = text(value),
            7 if value.len() >= 4 => {
                a.capabilities = capabilities(u16::from_be_bytes([value[2], value[3]]));
            }
            8 => {
                if let Some(address) = management(value) {
                    a.management.push(address);
                }
            }
            127 if value.len() >= 4 => {
                let (oui, subtype, data) = ([value[0], value[1], value[2]], value[3], &value[4..]);
                match (oui, subtype) {
                    (IEEE_8021, 1) if data.len() >= 2 => {
                        let vlan = u16::from_be_bytes([data[0], data[1]]);
                        a.native_vlan = (vlan != 0).then_some(vlan);
                    }
                    (IEEE_8023, 1) if data.len() >= 5 => {
                        let mau = u16::from_be_bytes([data[3], data[4]]);
                        if let Some((speed, full)) = mau_type(mau) {
                            a.speed_mbps = Some(speed);
                            a.full_duplex = Some(full);
                        }
                    }
                    (IEEE_8023, 2) if data.len() >= 7 => {
                        // 802.3at: the power the switch allocated, in 0.1 W.
                        let allocated = u16::from_be_bytes([data[5], data[6]]);
                        a.poe
                            .get_or_insert(format!("{} W allocated", tenths(allocated)));
                    }
                    (IEEE_8023, 2) if data.len() >= 3 => {
                        a.poe
                            .get_or_insert(format!("class {}", data[2].saturating_sub(1)));
                    }
                    (MED, 2) if data.len() >= 4 => {
                        // Network policy: application 1 is voice.
                        let policy = u32::from_be_bytes([0, data[1], data[2], data[3]]);
                        let unknown = policy & (1 << 23) != 0;
                        let vlan = ((policy >> 9) & 0x0FFF) as u16;
                        if data[0] == 1 && !unknown && vlan != 0 {
                            a.voice_vlan = Some(vlan);
                        }
                    }
                    (MED, 3) => a.location = location(data),
                    (MED, 4) if data.len() >= 3 => {
                        let watts = tenths(u16::from_be_bytes([data[1], data[2]]));
                        let pse = data[0] >> 6 == 0;
                        a.poe = Some(if pse {
                            format!("{watts} W available (LLDP-MED)")
                        } else {
                            format!("{watts} W requested (LLDP-MED)")
                        });
                    }
                    (MED, 7) => software_revision = text(data),
                    (MED, 10) => model = text(data),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    a.ttl = ttl?;
    a.port = port_id
        .as_deref()
        .map(short_port)
        .or_else(|| a.port_description.clone());
    a.platform = model;
    a.software = software_revision.or_else(|| description.as_deref().map(short_software));
    Some(a)
}

/// A chassis or port ID as text: MAC addresses as `aa:bb:…`, network
/// addresses as the address, names as they are.
fn id(value: &[u8], port: bool) -> Option<String> {
    let (&subtype, rest) = value.split_first()?;
    let (mac, network) = if port { (3, 4) } else { (4, 5) };
    if subtype == mac && rest.len() == 6 {
        Some(mac_text(rest))
    } else if subtype == network {
        address(rest).map(|a| a.to_string())
    } else {
        text(rest)
    }
}

/// An IANA address family byte and the address.
fn address(value: &[u8]) -> Option<IpAddr> {
    let (&family, rest) = value.split_first()?;
    match (family, rest.len()) {
        (1, 4) => Some(IpAddr::V4(Ipv4Addr::new(
            rest[0], rest[1], rest[2], rest[3],
        ))),
        (2, 16) => Some(IpAddr::V6(Ipv6Addr::from(<[u8; 16]>::try_from(rest).ok()?))),
        _ => None,
    }
}

fn management(value: &[u8]) -> Option<IpAddr> {
    let length = usize::from(*value.first()?);
    address(value.get(1..1 + length)?)
}

/// Enabled system capabilities, as switches name them.
fn capabilities(bits: u16) -> Vec<&'static str> {
    const NAMES: [(u16, &str); 8] = [
        (1 << 2, "Switch"),
        (1 << 4, "Router"),
        (1 << 3, "Access point"),
        (1 << 5, "Phone"),
        (1 << 1, "Repeater"),
        (1 << 6, "Cable device"),
        (1 << 7, "Station"),
        (1 << 0, "Other"),
    ];
    NAMES
        .into_iter()
        .filter(|(bit, _)| bits & bit != 0)
        .map(|(_, name)| name)
        .collect()
}

/// Speed in Mbit/s and full duplex, from an operational MAU type (RFC 4836).
fn mau_type(mau: u16) -> Option<(u32, bool)> {
    Some(match mau {
        10..=13 => (10, !mau.is_multiple_of(2)),
        15..=20 => (100, mau.is_multiple_of(2)),
        21..=30 => (1000, mau.is_multiple_of(2)),
        31..=41 => (10_000, true),
        44..=46 => (100, true),
        47..=49 => (1000, true),
        _ => return None,
    })
}

/// A civic address (its parts, in order) or an emergency number.
fn location(data: &[u8]) -> Option<String> {
    let (&format, rest) = data.split_first()?;
    match format {
        2 => {
            let length = usize::from(*rest.first()?);
            let civic = rest.get(1..1 + length)?;
            // What (1), country code (2), then CAtype, length, value.
            let mut parts = Vec::new();
            let mut at = 3;
            while at + 2 <= civic.len() {
                let size = usize::from(civic[at + 1]);
                let value = civic.get(at + 2..at + 2 + size)?;
                if let Some(part) = text(value) {
                    parts.push(part);
                }
                at += 2 + size;
            }
            (!parts.is_empty()).then(|| parts.join(", "))
        }
        3 => text(rest),
        _ => None,
    }
}

fn tenths(value: u16) -> String {
    format!("{}.{}", value / 10, value % 10)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::neighbors::fixture;

    #[test]
    fn a_cisco_switch_announcement_decodes_to_its_details() {
        let a = decode(&fixture(include_str!("fixtures/lldp-cisco-2960x.hex"))).unwrap();

        assert_eq!(a.protocol, Protocol::Lldp);
        assert_eq!(a.source, [0x00, 0x1B, 0x54, 0xAA, 0xBB, 0x8C]);
        assert_eq!(a.chassis.as_deref(), Some("00:1b:54:aa:bb:80"));
        assert_eq!(a.name.as_deref(), Some("core-sw-01"));
        assert_eq!(a.port.as_deref(), Some("Gi1/0/12"));
        assert_eq!(a.port_description.as_deref(), Some("GigabitEthernet1/0/12"));
        assert_eq!(a.ttl, 120);
        assert_eq!(a.management, [IpAddr::from([192, 168, 50, 2])]);
        assert_eq!(a.native_vlan, Some(50));
        assert_eq!(a.voice_vlan, Some(150));
        assert_eq!(a.capabilities, ["Switch"]);
        assert_eq!(a.speed_mbps, Some(1000));
        assert_eq!(a.full_duplex, Some(true));
        assert_eq!(a.poe.as_deref(), Some("15.4 W available (LLDP-MED)"));
        assert_eq!(a.location.as_deref(), Some("Rack B3, 2nd floor"));
        assert_eq!(a.platform.as_deref(), Some("WS-C2960X-48FPD-L"));
        assert_eq!(a.software.as_deref(), Some("IOS 15.2(7)E8"));
    }

    #[test]
    fn a_minimal_announcement_behind_a_vlan_tag_decodes() {
        let a = decode(&fixture(include_str!("fixtures/lldp-minimal-tagged.hex"))).unwrap();

        assert_eq!(a.chassis.as_deref(), Some("4c:5e:0c:11:22:33"));
        assert_eq!(a.port.as_deref(), Some("4c:5e:0c:11:22:36"));
        assert_eq!(a.name, None);
        assert_eq!(a.ttl, 120);
    }

    #[test]
    fn other_frames_and_cut_announcements_are_not_lldp() {
        let frame = fixture(include_str!("fixtures/lldp-cisco-2960x.hex"));
        assert_eq!(decode(&frame[..40]), None);
        assert_eq!(
            decode(&fixture(include_str!("fixtures/cdp-cisco-2960x.hex"))),
            None
        );
    }

    #[test]
    fn mau_types_give_speed_and_duplex() {
        assert_eq!(mau_type(16), Some((100, true)));
        assert_eq!(mau_type(15), Some((100, false)));
        assert_eq!(mau_type(30), Some((1000, true)));
        assert_eq!(mau_type(11), Some((10, true)));
        assert_eq!(mau_type(0), None);
    }
}
