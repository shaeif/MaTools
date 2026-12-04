//! Options the technician adds on the Options tab: how each kind of value
//! is typed and how it goes on the wire (RFC 2132, RFC 3397, RFC 3442).

use std::net::Ipv4Addr;

use super::packet::option;

/// How an option's value is typed and encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// IPv4 addresses, separated by commas or spaces: 4 bytes each.
    Addresses,
    /// Text, sent as its bytes.
    Text,
    /// Domain names for the search list (option 119), in DNS label form.
    Domains,
    /// Classless static routes (option 121): `10.1.0.0/16 192.168.50.1`,
    /// separated by commas.
    Routes,
    /// Raw bytes in hex: `01 0a ff`, `010aff` or `01:0a:ff`.
    Hex,
}

/// An option from the common list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Common {
    pub code: u8,
    pub name: &'static str,
    pub kind: Kind,
}

/// The options most often added, as the Options tab offers them.
pub const COMMON: [Common; 7] = [
    Common {
        code: 42,
        name: "NTP servers",
        kind: Kind::Addresses,
    },
    Common {
        code: 66,
        name: "TFTP server name",
        kind: Kind::Text,
    },
    Common {
        code: 67,
        name: "Boot file name",
        kind: Kind::Text,
    },
    Common {
        code: 119,
        name: "Domain search list",
        kind: Kind::Domains,
    },
    Common {
        code: 121,
        name: "Classless static routes",
        kind: Kind::Routes,
    },
    Common {
        code: 150,
        name: "TFTP server addresses",
        kind: Kind::Addresses,
    },
    Common {
        code: 252,
        name: "WPAD URL",
        kind: Kind::Text,
    },
];

/// Codes that come from the Settings tab or that the server itself manages,
/// so they can't be added.
pub fn is_reserved(code: u8) -> bool {
    matches!(
        code,
        option::PAD
            | option::SUBNET_MASK
            | option::ROUTER
            | option::DNS_SERVERS
            | option::DOMAIN_NAME
            | option::WINS_SERVERS
            | option::END
    ) || (option::REQUESTED_ADDRESS..=option::REBINDING_TIME).contains(&code)
        || code == option::CLIENT_ID
}

/// The kind an option code must have, for the common ones.
pub fn kind_of(code: u8) -> Option<Kind> {
    COMMON.iter().find(|c| c.code == code).map(|c| c.kind)
}

/// Why a typed value can't be sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadValue(pub &'static str);

/// The bytes to send for `typed`.
pub fn encode(kind: Kind, typed: &str) -> Result<Vec<u8>, BadValue> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Err(BadValue("the value is empty"));
    }
    let bytes = match kind {
        Kind::Addresses => {
            let mut bytes = Vec::new();
            for part in items(typed) {
                let address: Ipv4Addr = part.parse().map_err(|_| BadValue("not an address"))?;
                bytes.extend_from_slice(&address.octets());
            }
            bytes
        }
        Kind::Text => typed.as_bytes().to_vec(),
        Kind::Domains => {
            let mut bytes = Vec::new();
            for name in items(typed) {
                for label in name.trim_end_matches('.').split('.') {
                    if label.is_empty() || label.len() > 63 || !label.is_ascii() {
                        return Err(BadValue("not a domain name"));
                    }
                    bytes.push(label.len() as u8);
                    bytes.extend_from_slice(label.as_bytes());
                }
                bytes.push(0);
            }
            bytes
        }
        Kind::Routes => {
            let mut bytes = Vec::new();
            for route in typed
                .split([',', ';'])
                .map(str::trim)
                .filter(|r| !r.is_empty())
            {
                bytes.extend(encode_route(route)?);
            }
            bytes
        }
        Kind::Hex => {
            let digits: String = typed
                .chars()
                .filter(|c| !c.is_whitespace() && *c != ':' && *c != '-')
                .collect();
            let digits = digits.strip_prefix("0x").unwrap_or(&digits);
            if !digits.len().is_multiple_of(2) {
                return Err(BadValue("hex needs two digits per byte"));
            }
            (0..digits.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&digits[i..i + 2], 16))
                .collect::<Result<_, _>>()
                .map_err(|_| BadValue("not hex"))?
        }
    };
    if bytes.len() > 1020 {
        return Err(BadValue("the value is too long"));
    }
    Ok(bytes)
}

fn items(typed: &str) -> impl Iterator<Item = &str> {
    typed
        .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .filter(|s| !s.is_empty())
}

/// `10.1.0.0/16 192.168.50.1` → prefix, the significant octets, gateway.
fn encode_route(route: &str) -> Result<Vec<u8>, BadValue> {
    const BAD: BadValue = BadValue("a route is written like 10.1.0.0/16 192.168.50.1");
    let mut parts = route.split_whitespace();
    let (Some(destination), Some(gateway), None) = (parts.next(), parts.next(), parts.next())
    else {
        return Err(BAD);
    };
    let (network, prefix) = destination.split_once('/').ok_or(BAD)?;
    let network: Ipv4Addr = network.parse().map_err(|_| BAD)?;
    let prefix: u8 = prefix.parse().map_err(|_| BAD)?;
    let gateway: Ipv4Addr = gateway.parse().map_err(|_| BAD)?;
    if prefix > 32 {
        return Err(BAD);
    }
    let significant = usize::from(prefix).div_ceil(8);
    let mut bytes = vec![prefix];
    bytes.extend_from_slice(&network.octets()[..significant]);
    bytes.extend_from_slice(&gateway.octets());
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_four_bytes_each() {
        assert_eq!(
            encode(Kind::Addresses, "10.0.50.1, 10.0.50.2"),
            Ok(vec![10, 0, 50, 1, 10, 0, 50, 2])
        );
        assert!(encode(Kind::Addresses, "10.0.50").is_err());
    }

    #[test]
    fn text_is_sent_as_is() {
        assert_eq!(
            encode(Kind::Text, " pxelinux.0 "),
            Ok(b"pxelinux.0".to_vec())
        );
    }

    #[test]
    fn a_search_list_is_in_dns_label_form() {
        // RFC 3397 section 2, without compression.
        assert_eq!(
            encode(Kind::Domains, "eng.apple.com, marketing.apple.com"),
            Ok(b"\x03eng\x05apple\x03com\x00\x09marketing\x05apple\x03com\x00".to_vec())
        );
        assert!(encode(Kind::Domains, "bad..name").is_err());
    }

    #[test]
    fn routes_send_only_the_significant_octets() {
        // RFC 3442 section 3: 10.17.0.0/16 via 10.0.0.1, and a default route.
        assert_eq!(
            encode(Kind::Routes, "10.17.0.0/16 10.0.0.1, 0.0.0.0/0 10.0.0.254"),
            Ok(vec![16, 10, 17, 10, 0, 0, 1, 0, 10, 0, 0, 254])
        );
        assert!(encode(Kind::Routes, "10.17.0.0 10.0.0.1").is_err());
        assert!(encode(Kind::Routes, "10.17.0.0/33 10.0.0.1").is_err());
    }

    #[test]
    fn hex_is_read_in_any_common_spelling() {
        let expected = Ok(vec![0x01, 0x0A, 0xFF]);
        assert_eq!(encode(Kind::Hex, "01 0a ff"), expected);
        assert_eq!(encode(Kind::Hex, "010AFF"), expected);
        assert_eq!(encode(Kind::Hex, "01:0a:ff"), expected);
        assert_eq!(encode(Kind::Hex, "0x010aff"), expected);
        assert!(encode(Kind::Hex, "01a").is_err());
        assert!(encode(Kind::Hex, "zz").is_err());
    }

    #[test]
    fn empty_values_are_refused() {
        assert!(encode(Kind::Text, "  ").is_err());
    }

    #[test]
    fn settings_and_protocol_codes_are_reserved() {
        for code in [1, 3, 6, 15, 44, 51, 53, 54, 55, 0, 255] {
            assert!(is_reserved(code), "{code}");
        }
        for code in [42, 66, 67, 119, 121, 150, 252, 43, 60] {
            assert!(!is_reserved(code), "{code}");
        }
    }
}
