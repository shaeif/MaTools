//! MNDP (MikroTik Neighbor Discovery): a UDP broadcast to port [`PORT`],
//! so it is heard through an ordinary socket, without Npcap. After a
//! 4-byte header come fields with a 2-byte type and a 2-byte length. It has
//! no time to live; a neighbor is kept for [`HOLD_SECONDS`].

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use super::{Announcement, Protocol, text};

pub const PORT: u16 = 5678;
pub const HOLD_SECONDS: u16 = 180;

const MAC: u16 = 1;
const IDENTITY: u16 = 5;
const VERSION: u16 = 7;
const PLATFORM: u16 = 8;
const BOARD: u16 = 12;
const IPV6: u16 = 15;
const INTERFACE: u16 = 16;
const IPV4: u16 = 17;

/// Decodes one datagram received on UDP [`PORT`], sent from `from`. A
/// MikroTik announcing on several interfaces sends one per interface.
pub fn decode(datagram: &[u8], from: Option<IpAddr>) -> Option<Announcement> {
    let mut fields = datagram.get(4..)?;
    let mut announcement = Announcement {
        protocol: Protocol::Mndp,
        ttl: HOLD_SECONDS,
        ..Default::default()
    };
    let (mut mac, mut version, mut platform, mut board) = (None, None, None, None);
    while !fields.is_empty() {
        let kind = u16::from_be_bytes([*fields.first()?, *fields.get(1)?]);
        let length = usize::from(u16::from_be_bytes([*fields.get(2)?, *fields.get(3)?]));
        let value = fields.get(4..4 + length)?;
        fields = &fields[4 + length..];
        match kind {
            MAC => mac = <[u8; 6]>::try_from(value).ok(),
            IDENTITY => announcement.name = text(value),
            VERSION => version = text(value),
            PLATFORM => platform = text(value),
            BOARD => board = text(value),
            INTERFACE => {
                // RouterOS 7 names a bridge port `bridge/ether2`.
                announcement.port_description = text(value);
                announcement.port = announcement
                    .port_description
                    .as_deref()
                    .and_then(|p| p.rsplit('/').next())
                    .map(str::to_string);
            }
            IPV4 => {
                if let Ok(octets) = <[u8; 4]>::try_from(value) {
                    let address = Ipv4Addr::from(octets);
                    if !address.is_unspecified() {
                        announcement.management.push(IpAddr::V4(address));
                    }
                }
            }
            IPV6 => {
                if let Ok(octets) = <[u8; 16]>::try_from(value) {
                    let address = Ipv6Addr::from(octets);
                    if !address.is_unspecified() {
                        announcement.management.push(IpAddr::V6(address));
                    }
                }
            }
            _ => {}
        }
    }
    let mac = mac?;
    announcement.source = mac;
    announcement.chassis = Some(super::mac_text(&mac));
    if announcement.management.is_empty()
        && let Some(from) = from.filter(|f| !f.is_unspecified())
    {
        announcement.management.push(from);
    }
    let mikrotik = platform.as_deref() == Some("MikroTik");
    announcement.platform = match (platform, board) {
        (Some(platform), Some(board)) => Some(format!("{platform} {board}")),
        (platform, board) => platform.or(board),
    };
    announcement.software = version.map(|v| if mikrotik { format!("RouterOS {v}") } else { v });
    Some(announcement)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::neighbors::fixture;

    #[test]
    fn a_routerboard_announcement_decodes_to_its_name_port_and_address() {
        let a = decode(
            &fixture(include_str!("fixtures/mndp-rb4011.hex")),
            Some(IpAddr::from([192, 168, 88, 1])),
        )
        .unwrap();

        assert_eq!(a.protocol, Protocol::Mndp);
        assert_eq!(a.source, [0x48, 0xa9, 0x8a, 0x12, 0x34, 0x57]);
        assert_eq!(a.name.as_deref(), Some("gw-mikrotik"));
        assert_eq!(a.port.as_deref(), Some("ether2"));
        assert_eq!(a.port_description.as_deref(), Some("bridge/ether2"));
        assert_eq!(a.management, [IpAddr::from([192, 168, 88, 1])]);
        assert_eq!(a.platform.as_deref(), Some("MikroTik RB4011iGS+"));
        assert_eq!(a.software.as_deref(), Some("RouterOS 7.14.3 (stable)"));
        assert_eq!(a.ttl, HOLD_SECONDS);
    }

    #[test]
    fn without_an_address_field_the_sender_is_the_address() {
        // Header, then only the MAC and identity.
        let mut datagram = vec![0, 0, 0, 7];
        datagram.extend_from_slice(&[0, 1, 0, 6, 0x48, 0xa9, 0x8a, 0, 0, 1]);
        datagram.extend_from_slice(&[0, 5, 0, 2, b'r', b'1']);

        let a = decode(&datagram, Some(IpAddr::from([10, 0, 0, 9]))).unwrap();

        assert_eq!(a.management, [IpAddr::from([10, 0, 0, 9])]);
        assert_eq!(a.name.as_deref(), Some("r1"));
        assert_eq!(a.platform, None);
    }

    #[test]
    fn refresh_requests_and_broken_datagrams_are_not_neighbors() {
        // What WinBox sends to ask for announcements: the header alone.
        assert_eq!(decode(&[0, 0, 0, 0], None), None);
        // A field longer than the datagram.
        assert_eq!(decode(&[0, 0, 0, 1, 0, 1, 0, 6, 0x48], None), None);
        assert_eq!(decode(b"<14>a syslog line", None), None);
    }
}
