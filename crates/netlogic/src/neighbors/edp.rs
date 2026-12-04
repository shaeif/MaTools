//! EDP (Extreme Discovery Protocol): a header with the switch's MAC, then
//! fields each marked 0x99. EDP has no time to live; Extreme switches send
//! every 30 s, and a neighbor is kept for [`HOLD_SECONDS`].

use std::net::{IpAddr, Ipv4Addr};

use super::{Announcement, Protocol, ethernet, mac_text, text};

pub const MULTICAST: [u8; 6] = [0x00, 0xE0, 0x2B, 0x00, 0x00, 0x00];
/// 802.2 LLC and SNAP with Extreme's OUI and EDP's protocol ID.
const SNAP: [u8; 8] = [0xAA, 0xAA, 0x03, 0x00, 0xE0, 0x2B, 0x00, 0xBB];
pub const HOLD_SECONDS: u16 = 180;
/// Version, reserved, length, checksum, sequence, machine ID type, MAC.
const HEADER: usize = 16;

pub fn decode(frame: &[u8]) -> Option<Announcement> {
    let (destination, source, length, payload) = ethernet(frame)?;
    if destination != MULTICAST || length > 1500 || !payload.starts_with(&SNAP) {
        return None;
    }
    let edp = payload.get(SNAP.len()..)?;
    let machine = edp.get(10..HEADER)?;
    let mut a = Announcement {
        protocol: Protocol::Edp,
        source,
        chassis: Some(mac_text(machine)),
        ttl: HOLD_SECONDS,
        ..Default::default()
    };
    let mut at = HEADER;
    while at + 4 <= edp.len() {
        if edp[at] != 0x99 {
            return None;
        }
        let kind = edp[at + 1];
        let length = usize::from(u16::from_be_bytes([edp[at + 2], edp[at + 3]]));
        if length < 4 {
            return None;
        }
        let value = edp.get(at + 4..at + length)?;
        at += length;
        match kind {
            0 => break,
            1 => a.name = text(value),
            2 if value.len() >= 16 => {
                let slot = u16::from_be_bytes([value[0], value[1]]);
                let port = u16::from_be_bytes([value[2], value[3]]);
                // Sent counted from 0; switches show them from 1.
                a.port = Some(format!("{}:{}", slot + 1, port + 1));
                a.software = Some(format!(
                    "ExtremeXOS {}.{}.{}.{}",
                    value[12], value[13], value[14], value[15]
                ));
            }
            5 if value.len() >= 12 => {
                let address = Ipv4Addr::new(value[8], value[9], value[10], value[11]);
                if !address.is_unspecified() && !a.management.contains(&IpAddr::V4(address)) {
                    a.management.push(IpAddr::V4(address));
                }
            }
            _ => {}
        }
    }
    Some(a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::neighbors::fixture;

    #[test]
    fn an_extreme_switch_announcement_decodes() {
        let a = decode(&fixture(include_str!("fixtures/edp-x460.hex"))).unwrap();

        assert_eq!(a.protocol, Protocol::Edp);
        assert_eq!(a.name.as_deref(), Some("x460-core"));
        assert_eq!(a.chassis.as_deref(), Some("00:04:96:aa:bb:00"));
        assert_eq!(a.port.as_deref(), Some("1:8"));
        assert_eq!(a.software.as_deref(), Some("ExtremeXOS 22.6.1.4"));
        assert_eq!(a.management, [IpAddr::from([10, 30, 0, 2])]);
        assert_eq!(a.ttl, HOLD_SECONDS);
    }

    #[test]
    fn other_frames_are_not_edp() {
        assert_eq!(
            decode(&fixture(include_str!("fixtures/cdp-cisco-2960x.hex"))),
            None
        );
    }
}
