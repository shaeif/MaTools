//! Wake-on-LAN: the magic packet, and MAC addresses as people type them.

/// A magic packet: six `FF` bytes, then the MAC sixteen times.
pub fn magic_packet(mac: [u8; 6]) -> [u8; 102] {
    let mut packet = [0xFF; 102];
    for copy in packet[6..].as_chunks_mut::<6>().0 {
        copy.copy_from_slice(&mac);
    }
    packet
}

/// A MAC address typed as `AA-BB-CC-DD-EE-FF`, `aa:bb:cc:dd:ee:ff`,
/// `aabb.ccdd.eeff` or `AABBCCDDEEFF`.
pub fn parse_mac(text: &str) -> Option<[u8; 6]> {
    let text = text.trim();
    let digits: String = if text.contains(['-', ':']) {
        let parts: Vec<&str> = text.split(['-', ':']).collect();
        if parts.len() != 6 || parts.iter().any(|p| p.len() != 2) {
            return None;
        }
        parts.concat()
    } else if text.contains('.') {
        let parts: Vec<&str> = text.split('.').collect();
        if parts.len() != 3 || parts.iter().any(|p| p.len() != 4) {
            return None;
        }
        parts.concat()
    } else {
        text.to_string()
    };
    if digits.len() != 12 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut mac = [0; 6];
    for (i, byte) in mac.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&digits[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(mac)
}

/// `AA-BB-CC-DD-EE-FF`, as Windows writes MAC addresses.
pub fn format_mac(mac: [u8; 6]) -> String {
    mac.iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAC: [u8; 6] = [0x00, 0x11, 0x32, 0x9A, 0xBC, 0xDE];

    #[test]
    fn the_magic_packet_is_six_ff_then_the_mac_sixteen_times() {
        let packet = magic_packet(MAC);

        assert_eq!(packet.len(), 102);
        assert_eq!(packet[..6], [0xFF; 6]);
        for copy in packet[6..].chunks(6) {
            assert_eq!(copy, MAC);
        }
    }

    #[test]
    fn macs_are_read_in_the_usual_spellings() {
        for text in [
            "00-11-32-9A-BC-DE",
            "00:11:32:9a:bc:de",
            "0011.329a.bcde",
            "0011329ABCDE",
            " 00-11-32-9a-bc-de ",
        ] {
            assert_eq!(parse_mac(text), Some(MAC), "{text}");
        }
    }

    #[test]
    fn what_is_not_a_mac_is_refused() {
        for text in [
            "",
            "00-11-32-9A-BC",
            "00-11-32-9A-BC-DE-FF",
            "0-11-32-9A-BC-DE0",
            "00-11-32-9A-BC-GG",
            "0011329ABCD",
            "00:11-32:9A-BC:DE:",
        ] {
            assert_eq!(parse_mac(text), None, "{text}");
        }
    }

    #[test]
    fn macs_are_written_the_windows_way() {
        assert_eq!(format_mac(MAC), "00-11-32-9A-BC-DE");
    }
}
