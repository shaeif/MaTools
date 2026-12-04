//! IP Scanner targets: the addresses a technician types, read into ranges
//! that are walked one address at a time. No size limit and both address
//! families, so a range is never listed in memory.
//!
//! Accepted, separated by commas or spaces:
//! - one address: `192.168.1.10`, `fe80::1`
//! - a range: `192.168.1.1-192.168.1.254`, or with only the last number
//!   changing, `192.168.1.1-254`
//! - a CIDR block: `10.0.0.0/24` (an address inside it works too). IPv4
//!   blocks larger than /31 leave out the network and broadcast addresses.

use std::net::IpAddr;

/// From `first` to `last`, both included, of one family.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub first: IpAddr,
    pub last: IpAddr,
}

impl Range {
    /// How many addresses (up to 2^128, hence `u128`; a whole IPv6 space
    /// counts as `u128::MAX`).
    pub fn len(&self) -> u128 {
        (number(self.last) - number(self.first)).saturating_add(1)
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    pub fn iter(&self) -> impl Iterator<Item = IpAddr> + Send + 'static + use<> {
        let (first, last, v4) = (number(self.first), number(self.last), self.first.is_ipv4());
        let mut next = Some(first);
        std::iter::from_fn(move || {
            let current = next?;
            next = (current < last).then(|| current + 1);
            Some(address(current, v4))
        })
    }
}

/// Everything to scan, in the order typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Targets(pub Vec<Range>);

impl Targets {
    pub fn len(&self) -> u128 {
        self.0
            .iter()
            .fold(0u128, |total, range| total.saturating_add(range.len()))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = IpAddr> + Send + 'static + use<> {
        self.0.clone().into_iter().flat_map(|range| range.iter())
    }
}

/// Text that isn't an address, range or block; carries the part that
/// failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadTarget(pub String);

/// Reads what was typed into the ranges to scan.
pub fn parse_targets(text: &str) -> Result<Targets, BadTarget> {
    // `a - b` with spaces is one range: join it before splitting.
    let joined = text.replace(['–', '—'], "-");
    let joined = joined
        .split('-')
        .map(str::trim)
        .collect::<Vec<_>>()
        .join("-");
    let ranges = joined
        .split([',', ';', ' ', '\t', '\n', '\r'])
        .filter(|part| !part.is_empty())
        .map(|part| parse_one(part).ok_or_else(|| BadTarget(part.to_string())))
        .collect::<Result<Vec<_>, _>>()?;
    if ranges.is_empty() {
        return Err(BadTarget(String::new()));
    }
    Ok(Targets(ranges))
}

fn parse_one(part: &str) -> Option<Range> {
    if let Some((address, prefix)) = part.split_once('/') {
        return block(address.parse().ok()?, prefix.parse().ok()?);
    }
    if let Some((first, last)) = part.split_once('-') {
        let first: IpAddr = first.parse().ok()?;
        let last: IpAddr = match last.parse() {
            Ok(last) => last,
            // `192.168.1.1-254`: only the last number given.
            Err(_) => match first {
                IpAddr::V4(v4) => {
                    let [a, b, c, _] = v4.octets();
                    IpAddr::from([a, b, c, last.parse::<u8>().ok()?])
                }
                IpAddr::V6(_) => return None,
            },
        };
        if first.is_ipv4() != last.is_ipv4() {
            return None;
        }
        let (first, last) = if number(first) <= number(last) {
            (first, last)
        } else {
            (last, first)
        };
        return Some(Range { first, last });
    }
    let single: IpAddr = part.parse().ok()?;
    Some(Range {
        first: single,
        last: single,
    })
}

fn block(address: IpAddr, prefix: u8) -> Option<Range> {
    let bits: u8 = if address.is_ipv4() { 32 } else { 128 };
    if prefix > bits {
        return None;
    }
    let host_bits = u32::from(bits - prefix);
    let host_mask = if host_bits == 128 {
        u128::MAX
    } else {
        (1u128 << host_bits) - 1
    };
    let network = number(address) & !host_mask;
    let (mut first, mut last) = (network, network | host_mask);
    if address.is_ipv4() && prefix < 31 {
        first += 1;
        last -= 1;
    }
    Some(Range {
        first: self::address(first, address.is_ipv4()),
        last: self::address(last, address.is_ipv4()),
    })
}

fn number(address: IpAddr) -> u128 {
    match address {
        IpAddr::V4(v4) => u128::from(u32::from(v4)),
        IpAddr::V6(v6) => u128::from(v6),
    }
}

fn address(number: u128, v4: bool) -> IpAddr {
    if v4 {
        IpAddr::from((number as u32).to_be_bytes())
    } else {
        IpAddr::from(number.to_be_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addresses(text: &str) -> Vec<String> {
        parse_targets(text)
            .unwrap()
            .iter()
            .map(|a| a.to_string())
            .collect()
    }

    #[test]
    fn a_cidr_block_leaves_out_network_and_broadcast() {
        let targets = parse_targets("192.168.1.0/29").unwrap();

        assert_eq!(targets.len(), 6);
        assert_eq!(
            addresses("192.168.1.0/29"),
            [
                "192.168.1.1",
                "192.168.1.2",
                "192.168.1.3",
                "192.168.1.4",
                "192.168.1.5",
                "192.168.1.6"
            ]
        );
    }

    #[test]
    fn an_address_inside_a_block_names_the_block() {
        assert_eq!(
            parse_targets("10.1.2.77/24").unwrap().0,
            [Range {
                first: "10.1.2.1".parse().unwrap(),
                last: "10.1.2.254".parse().unwrap(),
            }]
        );
        assert_eq!(addresses("10.0.0.6/31"), ["10.0.0.6", "10.0.0.7"]);
        assert_eq!(addresses("10.0.0.6/32"), ["10.0.0.6"]);
    }

    #[test]
    fn ranges_in_full_short_and_spaced_forms() {
        assert_eq!(
            addresses("192.168.1.250-192.168.2.1"),
            [
                "192.168.1.250",
                "192.168.1.251",
                "192.168.1.252",
                "192.168.1.253",
                "192.168.1.254",
                "192.168.1.255",
                "192.168.2.0",
                "192.168.2.1"
            ]
        );
        assert_eq!(
            addresses("10.0.0.1-3"),
            ["10.0.0.1", "10.0.0.2", "10.0.0.3"]
        );
        assert_eq!(addresses("10.0.0.3 – 10.0.0.2"), ["10.0.0.2", "10.0.0.3"]);
    }

    #[test]
    fn several_targets_are_scanned_in_the_order_typed() {
        assert_eq!(
            addresses("10.0.0.9, 10.0.0.1-2 fe80::1"),
            ["10.0.0.9", "10.0.0.1", "10.0.0.2", "fe80::1"]
        );
    }

    #[test]
    fn there_is_no_size_limit_and_ipv6_works() {
        assert_eq!(parse_targets("10.0.0.0/8").unwrap().len(), 16_777_214);
        assert_eq!(parse_targets("0.0.0.0/0").unwrap().len(), (1 << 32) - 2);
        let v6 = parse_targets("2001:db8::/64").unwrap();
        assert_eq!(v6.len(), 1u128 << 64);
        assert_eq!(
            v6.iter().take(2).map(|a| a.to_string()).collect::<Vec<_>>(),
            ["2001:db8::", "2001:db8::1"]
        );
        assert_eq!(parse_targets("::/0").unwrap().len(), u128::MAX);
        assert_eq!(
            addresses("2001:db8::fe-2001:db8::100"),
            ["2001:db8::fe", "2001:db8::ff", "2001:db8::100"]
        );
    }

    #[test]
    fn the_last_address_of_the_space_ends_the_walk() {
        assert_eq!(
            addresses("255.255.255.254-255.255.255.255"),
            ["255.255.255.254", "255.255.255.255"]
        );
    }

    #[test]
    fn what_is_not_a_target_is_named() {
        for (bad, part) in [
            ("192.168.1.300", "192.168.1.300"),
            ("10.0.0.0/33", "10.0.0.0/33"),
            ("10.0.0.1-fe80::1", "10.0.0.1-fe80::1"),
            ("fe80::1-ff", "fe80::1-ff"),
            ("10.0.0.1, printer", "printer"),
            ("  ", ""),
        ] {
            assert_eq!(parse_targets(bad), Err(BadTarget(part.into())), "{bad}");
        }
    }
}
