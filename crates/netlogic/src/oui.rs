//! Who made a network card, from the first three bytes of its MAC address
//! (the OUI). Uses a bundled copy of the public IEEE MA-L list
//! (`data/oui.txt`, rebuilt by `data/update_oui.py`).

use std::sync::OnceLock;

static LIST: &str = include_str!("../data/oui.txt");

/// The organisation the MAC's OUI is assigned to. `None` for an unknown
/// OUI, a malformed MAC, or a locally administered (random) address.
pub fn vendor(mac: &str) -> Option<&'static str> {
    let bytes = parse_mac(mac)?;
    if bytes[0] & 0x02 != 0 {
        return None;
    }
    let key = u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]);
    let table = table();
    let at = table
        .binary_search_by_key(&key, |(prefix, _)| *prefix)
        .ok()?;
    Some(table[at].1)
}

/// The list as sorted `(OUI, organisation)` pairs, read on first use.
fn table() -> &'static [(u32, &'static str)] {
    static TABLE: OnceLock<Vec<(u32, &'static str)>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table: Vec<(u32, &'static str)> = LIST
            .lines()
            .filter_map(|line| {
                let (prefix, name) = line.split_once('\t')?;
                Some((u32::from_str_radix(prefix, 16).ok()?, name.trim()))
            })
            .collect();
        table.sort_unstable_by_key(|(prefix, _)| *prefix);
        table
    })
}

/// `AA-BB-CC-DD-EE-FF`, `aa:bb:cc:dd:ee:ff` or `aabb.ccdd.eeff`.
fn parse_mac(mac: &str) -> Option<[u8; 6]> {
    let hex: String = mac.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if hex.len() != 12
        || mac
            .chars()
            .any(|c| !c.is_ascii_hexdigit() && !"-:.".contains(c))
    {
        return None;
    }
    let mut bytes = [0u8; 6];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_makers_are_named_in_any_mac_spelling() {
        assert_eq!(vendor("B8-27-EB-12-34-56"), Some("Raspberry Pi Foundation"));
        assert_eq!(vendor("00:15:5d:00:00:01"), Some("Microsoft Corporation"));
        assert_eq!(vendor("9cc9.eb18.5e9f"), Some("NETGEAR"));
    }

    #[test]
    fn unknown_random_and_malformed_macs_have_no_maker() {
        // Locally administered: phones and PCs with private addresses.
        assert_eq!(vendor("02-CB-74-D5-91-26"), None);
        assert_eq!(vendor("EE-6A-A2-57-6D-4A"), None);
        assert_eq!(vendor("not a mac"), None);
        assert_eq!(vendor("00-15-5D"), None);
    }

    #[test]
    fn the_bundled_list_is_complete() {
        assert!(table().len() > 30_000, "{}", table().len());
    }
}
