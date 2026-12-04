//! SONMP (Nortel, later Avaya and Extreme VSP): a fixed hello with the
//! switch's address, slot and port. It names no device and has no time to
//! live; a neighbor is kept for [`HOLD_SECONDS`].

use std::net::{IpAddr, Ipv4Addr};

use super::{Announcement, Protocol, ethernet};

/// Flatnet hello, and the autodiscovery address.
pub const MULTICASTS: [[u8; 6]; 2] = [
    [0x01, 0x00, 0x81, 0x00, 0x01, 0x00],
    [0x01, 0x00, 0x81, 0x00, 0x01, 0x01],
];
/// 802.2 LLC and SNAP with Nortel's OUI; the protocol ID follows.
const SNAP: [u8; 6] = [0xAA, 0xAA, 0x03, 0x00, 0x00, 0x81];
pub const HOLD_SECONDS: u16 = 180;

pub fn decode(frame: &[u8]) -> Option<Announcement> {
    let (destination, source, length, payload) = ethernet(frame)?;
    if !MULTICASTS.contains(&destination) || length > 1500 || !payload.starts_with(&SNAP) {
        return None;
    }
    let hello = payload.get(SNAP.len() + 2..SNAP.len() + 2 + 11)?;
    let address = Ipv4Addr::new(hello[0], hello[1], hello[2], hello[3]);
    // Segment identifier: the last two bytes are slot and port.
    let (slot, port) = (hello[5], hello[6]);
    Some(Announcement {
        protocol: Protocol::Sonmp,
        source,
        chassis: Some(address.to_string()),
        port: Some(format!("{slot}/{port}")),
        management: if address.is_unspecified() {
            Vec::new()
        } else {
            vec![IpAddr::V4(address)]
        },
        ttl: HOLD_SECONDS,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::neighbors::fixture;

    #[test]
    fn a_vsp_hello_decodes_to_its_address_and_port() {
        let a = decode(&fixture(include_str!("fixtures/sonmp-vsp.hex"))).unwrap();

        assert_eq!(a.protocol, Protocol::Sonmp);
        assert_eq!(a.port.as_deref(), Some("1/7"));
        assert_eq!(a.management, [IpAddr::from([10, 40, 0, 2])]);
        assert_eq!(a.chassis.as_deref(), Some("10.40.0.2"));
        assert_eq!(a.name, None);
        assert_eq!(a.ttl, HOLD_SECONDS);
    }

    #[test]
    fn other_frames_are_not_sonmp() {
        assert_eq!(
            decode(&fixture(include_str!("fixtures/lldp-cisco-2960x.hex"))),
            None
        );
    }
}
