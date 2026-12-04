//! The check for a Foreign DHCP server: before serving on an interface,
//! MaTools broadcasts a DISCOVER as a client would and listens for anyone
//! else's OFFER.

use std::net::Ipv4Addr;

use super::packet::{BOOT_REPLY, BOOT_REQUEST, BROADCAST_FLAG, MessageType, Packet, option};

/// The hardware address used when the adapter's own is unknown: locally
/// administered, so it can't clash with a real device.
pub const FALLBACK_MAC: [u8; 6] = [0x02, 0x4D, 0x41, 0x54, 0x4F, 0x4C];

/// The DISCOVER to broadcast. It asks for the broadcast flag so the answer
/// reaches the probe without an address.
pub fn discover(mac: [u8; 6], xid: u32) -> Packet {
    let mut chaddr = [0u8; 16];
    chaddr[..6].copy_from_slice(&mac);
    Packet {
        op: BOOT_REQUEST,
        htype: 1,
        hlen: 6,
        hops: 0,
        xid,
        secs: 0,
        flags: BROADCAST_FLAG,
        ciaddr: Ipv4Addr::UNSPECIFIED,
        yiaddr: Ipv4Addr::UNSPECIFIED,
        siaddr: Ipv4Addr::UNSPECIFIED,
        giaddr: Ipv4Addr::UNSPECIFIED,
        chaddr,
        sname: [0; 64],
        file: [0; 128],
        options: vec![
            (option::MESSAGE_TYPE, vec![MessageType::Discover as u8]),
            (option::PARAMETER_REQUEST_LIST, vec![1, 3, 6, 15]),
        ],
    }
}

/// The Foreign DHCP server that sent `reply`, if it answers our DISCOVER
/// `xid` and isn't this PC (`ours`). The server is named by its server
/// identifier (option 54), else by the sender's address.
pub fn foreign_server(
    reply: &Packet,
    xid: u32,
    sender: Ipv4Addr,
    ours: &[Ipv4Addr],
) -> Option<Ipv4Addr> {
    if reply.op != BOOT_REPLY || reply.xid != xid {
        return None;
    }
    if !matches!(
        reply.message_type(),
        Some(MessageType::Offer | MessageType::Ack | MessageType::Nak)
    ) {
        return None;
    }
    let server = reply
        .address_option(option::SERVER_ID)
        .filter(|a| !a.is_unspecified())
        .unwrap_or(sender);
    (!ours.contains(&server) && !ours.contains(&sender)).then_some(server)
}

/// `AA-BB-CC-DD-EE-FF` (or with colons) as bytes.
pub fn parse_mac(text: &str) -> Option<[u8; 6]> {
    let parts: Vec<u8> = text
        .split(['-', ':'])
        .map(|p| u8::from_str_radix(p, 16).ok().filter(|_| p.len() == 2))
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const US: Ipv4Addr = Ipv4Addr::new(192, 168, 50, 1);
    const ROUTER: Ipv4Addr = Ipv4Addr::new(192, 168, 50, 254);

    fn offer(xid: u32, server_id: Option<Ipv4Addr>) -> Packet {
        let mut packet = discover(FALLBACK_MAC, xid);
        packet.op = BOOT_REPLY;
        packet.yiaddr = Ipv4Addr::new(192, 168, 50, 77);
        packet.options = vec![(option::MESSAGE_TYPE, vec![MessageType::Offer as u8])];
        if let Some(id) = server_id {
            packet
                .options
                .push((option::SERVER_ID, id.octets().to_vec()));
        }
        packet
    }

    #[test]
    fn the_discover_is_a_broadcast_request_that_survives_the_wire() {
        let packet = discover([0x3C, 0x7C, 0x3F, 1, 2, 3], 7);

        let parsed = Packet::parse(&packet.encode()).unwrap();

        assert_eq!(parsed.message_type(), Some(MessageType::Discover));
        assert_eq!(parsed.flags & BROADCAST_FLAG, BROADCAST_FLAG);
        assert_eq!(parsed.mac(), "3C-7C-3F-01-02-03");
    }

    #[test]
    fn an_offer_names_the_foreign_server_by_its_identifier() {
        let found = foreign_server(
            &offer(7, Some(ROUTER)),
            7,
            Ipv4Addr::new(10, 0, 0, 9),
            &[US],
        );

        assert_eq!(found, Some(ROUTER));
    }

    #[test]
    fn an_offer_without_an_identifier_names_the_sender() {
        assert_eq!(
            foreign_server(&offer(7, None), 7, ROUTER, &[US]),
            Some(ROUTER)
        );
    }

    #[test]
    fn our_own_answers_and_other_conversations_are_not_foreign() {
        assert_eq!(foreign_server(&offer(7, Some(US)), 7, US, &[US]), None);
        assert_eq!(
            foreign_server(&offer(8, Some(ROUTER)), 7, ROUTER, &[US]),
            None
        );
        assert_eq!(
            foreign_server(&discover(FALLBACK_MAC, 7), 7, ROUTER, &[US]),
            None
        );
    }

    #[test]
    fn reads_mac_addresses_as_windows_writes_them() {
        assert_eq!(
            parse_mac("3C-7C-3F-1A-2B-3C"),
            Some([0x3C, 0x7C, 0x3F, 0x1A, 0x2B, 0x3C])
        );
        assert_eq!(
            parse_mac("3c:7c:3f:1a:2b:3c"),
            Some([0x3C, 0x7C, 0x3F, 0x1A, 0x2B, 0x3C])
        );
        assert_eq!(parse_mac("3C-7C-3F"), None);
        assert_eq!(parse_mac("not a mac"), None);
    }
}
