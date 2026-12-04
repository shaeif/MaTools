//! NetBIOS name status (RFC 1002 NBSTAT): asks a Windows PC, NAS or
//! printer for its names on UDP 137, for when an address has no reverse
//! DNS name.

pub const PORT: u16 = 137;

/// The name-status request for "*", with transaction id `id`.
pub fn status_query(id: u16) -> Vec<u8> {
    let mut packet = Vec::with_capacity(50);
    packet.extend_from_slice(&id.to_be_bytes());
    // Flags 0, one question, no answers or records.
    packet.extend_from_slice(&[0, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
    packet.push(32);
    let mut name = [0u8; 16];
    name[0] = b'*';
    for byte in name {
        packet.push(b'A' + (byte >> 4));
        packet.push(b'A' + (byte & 0x0f));
    }
    packet.push(0);
    // NBSTAT, class IN.
    packet.extend_from_slice(&[0, 0x21, 0, 1]);
    packet
}

/// The device's own name from a name-status answer to transaction `id`:
/// its unique workstation name (suffix 00), else its server name (20).
pub fn name_from_status(reply: &[u8], id: u16) -> Option<String> {
    if reply.len() < 12 || reply[..2] != id.to_be_bytes() || reply[2] & 0x80 == 0 {
        return None;
    }
    // Skip the answer's name: labels up to a zero, or a pointer.
    let mut at = 12;
    loop {
        let length = *reply.get(at)?;
        if length == 0 {
            at += 1;
            break;
        }
        if length & 0xc0 == 0xc0 {
            at += 2;
            break;
        }
        at += 1 + usize::from(length);
    }
    // Type, class, TTL, data length, then the count of names.
    if reply.get(at..at + 2)? != [0, 0x21] {
        return None;
    }
    at += 10;
    let count = usize::from(*reply.get(at)?);
    at += 1;
    let names: Vec<(String, u8, bool)> = (0..count)
        .filter_map(|i| {
            let entry = reply.get(at + i * 18..at + i * 18 + 18)?;
            let name = String::from_utf8_lossy(&entry[..15]).trim_end().to_string();
            let group = entry[16] & 0x80 != 0;
            Some((name, entry[15], group))
        })
        .collect();
    [0x00, 0x20].into_iter().find_map(|suffix| {
        names
            .iter()
            .find(|(name, s, group)| *s == suffix && !group && !name.is_empty())
            .map(|(name, _, _)| name.clone())
    })
}

/// A name-status answer listing `names` (name, suffix, group), as a
/// device sends it. For tests and the fake host.
pub fn status_answer(id: u16, names: &[(&str, u8, bool)]) -> Vec<u8> {
    let mut packet = id.to_be_bytes().to_vec();
    packet.extend_from_slice(&[0x84, 0x00, 0, 0, 0, 1, 0, 0, 0, 0]);
    packet.extend_from_slice(&status_query(0)[12..46]);
    packet.extend_from_slice(&[0, 0x21, 0, 1, 0, 0, 0, 0]);
    packet.extend_from_slice(&((names.len() * 18 + 47) as u16).to_be_bytes());
    packet.push(names.len() as u8);
    for (name, suffix, group) in names {
        let mut entry = format!("{name:<15}").into_bytes();
        entry.push(*suffix);
        entry.extend_from_slice(&[if *group { 0x84 } else { 0x04 }, 0]);
        packet.extend_from_slice(&entry);
    }
    packet.extend_from_slice(&[0; 46]);
    packet
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_query_asks_for_the_status_of_star() {
        let query = status_query(0x1234);

        assert_eq!(query.len(), 50);
        assert_eq!(&query[..2], &[0x12, 0x34]);
        assert_eq!(&query[13..15], b"CK");
        assert_eq!(&query[15..45], [b'A'; 30]);
        assert_eq!(&query[46..], &[0, 0x21, 0, 1]);
    }

    #[test]
    fn the_unique_workstation_name_is_taken() {
        let reply = status_answer(
            7,
            &[
                ("WORKGROUP", 0x00, true),
                ("NAS-01", 0x20, false),
                ("NAS-01", 0x00, false),
            ],
        );

        assert_eq!(name_from_status(&reply, 7), Some("NAS-01".into()));
    }

    #[test]
    fn a_server_name_is_taken_without_a_workstation_name() {
        let reply = status_answer(7, &[("PRINTER", 0x20, false)]);

        assert_eq!(name_from_status(&reply, 7), Some("PRINTER".into()));
    }

    #[test]
    fn other_answers_give_no_name() {
        assert_eq!(
            name_from_status(&status_answer(8, &[("PC", 0, false)]), 7),
            None
        );
        assert_eq!(
            name_from_status(&status_answer(7, &[("WG", 0, true)]), 7),
            None
        );
        assert_eq!(name_from_status(&status_query(7), 7), None);
        assert_eq!(name_from_status(&[0, 7, 0x84], 7), None);
    }
}
