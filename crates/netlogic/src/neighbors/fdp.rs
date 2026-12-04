//! FDP (Foundry Discovery Protocol, also on Brocade and Ruckus ICX
//! switches): CDP's layout under Foundry's identifier.

use super::{Announcement, Protocol, cdp, ethernet};

pub const MULTICAST: [u8; 6] = [0x01, 0xE0, 0x52, 0xCC, 0xCC, 0xCC];
/// 802.2 LLC and SNAP with Foundry's OUI and FDP's protocol ID.
const SNAP: [u8; 8] = [0xAA, 0xAA, 0x03, 0x00, 0xE0, 0x52, 0x20, 0x00];

pub fn decode(frame: &[u8]) -> Option<Announcement> {
    let (destination, source, length, payload) = ethernet(frame)?;
    if destination != MULTICAST || length > 1500 || !payload.starts_with(&SNAP) {
        return None;
    }
    cdp::decode_body(Protocol::Fdp, source, payload.get(SNAP.len()..)?)
}

#[cfg(test)]
mod tests {
    use std::net::IpAddr;

    use super::*;
    use crate::neighbors::fixture;

    #[test]
    fn a_ruckus_icx_announcement_decodes() {
        let a = decode(&fixture(include_str!("fixtures/fdp-icx7150.hex"))).unwrap();

        assert_eq!(a.protocol, Protocol::Fdp);
        assert_eq!(a.name.as_deref(), Some("icx7150-lab"));
        assert_eq!(a.port.as_deref(), Some("ethernet1/1/5"));
        assert_eq!(a.management, [IpAddr::from([10, 20, 0, 3])]);
        assert_eq!(a.capabilities, ["Switch"]);
        assert_eq!(a.platform.as_deref(), Some("ICX7150-48P"));
        assert_eq!(
            a.software.as_deref(),
            Some("Version 08.0.95dT213 Compiled on Mar 1 2023")
        );
        assert_eq!(a.ttl, 180);
    }

    #[test]
    fn cdp_is_not_fdp() {
        assert_eq!(
            decode(&fixture(include_str!("fixtures/cdp-cisco-2960x.hex"))),
            None
        );
    }
}
