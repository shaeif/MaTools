//! Wi-Fi: channel numbers, channel width from a network's beacon, and the
//! key in a saved Wi-Fi profile.

/// The channel a centre frequency (MHz) belongs to, on 2.4, 5 or 6 GHz.
pub fn channel(frequency_mhz: u32) -> Option<u16> {
    let channel = match frequency_mhz {
        2484 => 14,
        2412..=2472 => (frequency_mhz - 2407) / 5,
        5955..=7115 => (frequency_mhz - 5950) / 5,
        5160..=5885 => (frequency_mhz - 5000) / 5,
        _ => return None,
    };
    u16::try_from(channel).ok()
}

const HT_OPERATION: u8 = 61;
const VHT_OPERATION: u8 = 192;
const EXTENSION: u8 = 255;
const HE_OPERATION: u8 = 36;

/// How wide the network's channel is (MHz), from the information elements
/// of its beacon: the 6 GHz, VHT and HT operation elements, widest known
/// first. `None` when the beacon says nothing about it.
pub fn channel_width(elements: &[u8]) -> Option<u16> {
    let mut ht = None;
    let mut vht = None;
    let mut six_ghz = None;
    for (id, body) in Elements(elements) {
        match id {
            HT_OPERATION if body.len() >= 2 => {
                ht = Some(if body[1] & 0x04 != 0 { 40 } else { 20 });
            }
            VHT_OPERATION if body.len() >= 3 => vht = vht_width(body[0], body[2]),
            EXTENSION if body.first() == Some(&HE_OPERATION) => six_ghz = he_6ghz_width(&body[1..]),
            _ => {}
        }
    }
    six_ghz.or(vht).or(ht)
}

/// VHT operation: 0 means "see HT", 1 is 80 MHz (160 or 80+80 when the
/// second centre segment is set), 2 and 3 are the old 160 and 80+80
/// encodings. 80+80 counts as 160.
fn vht_width(width: u8, segment1: u8) -> Option<u16> {
    match width {
        1 if segment1 != 0 => Some(160),
        1 => Some(80),
        2 | 3 => Some(160),
        _ => None,
    }
}

/// HE operation, for the 6 GHz operation information only (other bands
/// carry their width in the HT and VHT elements).
fn he_6ghz_width(body: &[u8]) -> Option<u16> {
    // Parameters (3), BSS colour (1), basic HE-MCS set (2).
    let parameters = u32::from_le_bytes([*body.first()?, *body.get(1)?, *body.get(2)?, 0]);
    let mut at = 6;
    if parameters & (1 << 14) != 0 {
        at += 3; // VHT operation information
    }
    if parameters & (1 << 15) != 0 {
        at += 1; // co-hosted BSSID indicator
    }
    if parameters & (1 << 17) == 0 {
        return None;
    }
    // Primary channel, then control: its low bits are the width.
    Some(match *body.get(at + 1)? & 0x03 {
        0 => 20,
        1 => 40,
        2 => 80,
        _ => 160,
    })
}

/// The `(id, body)` pairs of a run of information elements; stops at the
/// first one that runs past the end.
struct Elements<'a>(&'a [u8]);

impl<'a> Iterator for Elements<'a> {
    type Item = (u8, &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        let [id, length, rest @ ..] = self.0 else {
            return None;
        };
        let length = usize::from(*length);
        if rest.len() < length {
            self.0 = &[];
            return None;
        }
        let (body, after) = rest.split_at(length);
        self.0 = after;
        Some((*id, body))
    }
}

/// The key of a saved Wi-Fi profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileKey {
    /// The profile has no shared key (an open or enterprise network).
    None,
    Plain(String),
    /// Windows gave the key encrypted: the caller isn't allowed to see it.
    Protected,
}

/// Reads the key from a Wi-Fi profile's XML, as `WlanGetProfile` returns it.
pub fn profile_key(xml: &str) -> ProfileKey {
    let Some(key) = element(xml, "keyMaterial") else {
        return ProfileKey::None;
    };
    if element(xml, "protected").is_some_and(|p| p.trim() == "true") {
        return ProfileKey::Protected;
    }
    ProfileKey::Plain(unescape(key))
}

fn element<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&format!("</{name}>"))?;
    Some(&xml[start..start + end])
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frequencies_map_to_channels_on_each_band() {
        assert_eq!(channel(2412), Some(1));
        assert_eq!(channel(2437), Some(6));
        assert_eq!(channel(2484), Some(14));
        assert_eq!(channel(5180), Some(36));
        assert_eq!(channel(5745), Some(149));
        assert_eq!(channel(5955), Some(1));
        assert_eq!(channel(6115), Some(33));
        assert_eq!(channel(900), None);
    }

    #[test]
    fn an_ht_only_beacon_is_20_or_40_mhz() {
        assert_eq!(channel_width(&[61, 3, 6, 0x00, 0]), Some(20));
        assert_eq!(channel_width(&[61, 3, 6, 0x05, 0]), Some(40));
    }

    #[test]
    fn a_vht_beacon_is_80_or_160_mhz() {
        let ht = [61, 3, 36, 0x05, 0];
        assert_eq!(
            channel_width(&[&ht[..], &[192, 3, 1, 42, 0]].concat()),
            Some(80)
        );
        assert_eq!(
            channel_width(&[&ht[..], &[192, 3, 1, 42, 50]].concat()),
            Some(160)
        );
        assert_eq!(
            channel_width(&[&ht[..], &[192, 3, 2, 50, 0]].concat()),
            Some(160)
        );
        assert_eq!(
            channel_width(&[&ht[..], &[192, 3, 0, 0, 0]].concat()),
            Some(40)
        );
    }

    #[test]
    fn a_6ghz_beacon_carries_its_width_in_the_he_operation() {
        // Parameters with "6 GHz operation information present", colour,
        // basic MCS, then primary channel, control (80 MHz), segments, rate.
        let he = [
            255, 12, 36, 0x00, 0x00, 0x02, 0x01, 0xFF, 0xFF, 37, 0x02, 39, 0, 6,
        ];
        assert_eq!(channel_width(&he), Some(80));
    }

    #[test]
    fn a_beacon_without_operation_elements_has_no_known_width() {
        assert_eq!(channel_width(&[0, 4, b'L', b'a', b'b', b'!']), None);
        assert_eq!(channel_width(&[61, 30, 1]), None, "cut short");
    }

    #[test]
    fn the_key_is_read_from_a_profile() {
        let profile = r#"<?xml version="1.0"?><WLANProfile><name>Lab</name><MSM><security>
            <sharedKey><keyType>passPhrase</keyType><protected>false</protected>
            <keyMaterial>tea &amp; biscuits</keyMaterial></sharedKey></security></MSM></WLANProfile>"#;
        assert_eq!(
            profile_key(profile),
            ProfileKey::Plain("tea & biscuits".into())
        );
    }

    #[test]
    fn a_protected_key_or_none_is_told_apart() {
        let protected = "<sharedKey><protected>true</protected><keyMaterial>01000000D08C9DDF</keyMaterial></sharedKey>";
        assert_eq!(profile_key(protected), ProfileKey::Protected);
        assert_eq!(
            profile_key("<WLANProfile><name>Guest</name></WLANProfile>"),
            ProfileKey::None
        );
    }
}
