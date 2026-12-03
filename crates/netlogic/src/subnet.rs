//! IPv4 subnet maths: masks and prefixes, and whether a fixed address,
//! mask and gateway make sense together.

use std::net::Ipv4Addr;

/// `255.255.255.0` for 24. Prefixes over 32 count as 32.
pub fn mask_from_prefix(prefix: u8) -> Ipv4Addr {
    let prefix = u32::from(prefix.min(32));
    let bits = if prefix == 0 {
        0
    } else {
        u32::MAX << (32 - prefix)
    };
    Ipv4Addr::from(bits)
}

/// 24 for `255.255.255.0`; `None` if the ones aren't all on the left.
pub fn prefix_from_mask(mask: Ipv4Addr) -> Option<u8> {
    let bits = u32::from(mask);
    let ones = bits.leading_ones();
    (bits.checked_shl(ones).unwrap_or(0) == 0).then_some(ones as u8)
}

/// A mask as people type it: `255.255.255.0`, `24` or `/24`.
pub fn parse_mask(text: &str) -> Option<u8> {
    let text = text.trim();
    let prefix_text = text.strip_prefix('/').unwrap_or(text);
    if let Ok(prefix) = prefix_text.parse::<u8>() {
        return (prefix <= 32).then_some(prefix);
    }
    prefix_from_mask(text.parse().ok()?)
}

/// An address with its prefix: `192.168.1.23/24`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subnet {
    pub address: Ipv4Addr,
    pub prefix: u8,
}

impl Subnet {
    pub fn mask(&self) -> Ipv4Addr {
        mask_from_prefix(self.prefix)
    }

    pub fn network(&self) -> Ipv4Addr {
        Ipv4Addr::from(u32::from(self.address) & u32::from(self.mask()))
    }

    pub fn broadcast(&self) -> Ipv4Addr {
        Ipv4Addr::from(u32::from(self.address) | !u32::from(self.mask()))
    }

    pub fn contains(&self, other: Ipv4Addr) -> bool {
        u32::from(other) & u32::from(self.mask()) == u32::from(self.network())
    }
}

/// Why a fixed address can't be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixedAddressProblem {
    /// 0.0.0.0, loopback, multicast, 255.255.255.255 and the like.
    NotAHostAddress,
    /// The first address of its subnet.
    NetworkAddress,
    /// The last address of its subnet.
    BroadcastAddress,
    GatewayNotAHostAddress,
    GatewayOutsideSubnet,
    GatewayIsTheAddress,
}

/// Checks a fixed address, its prefix and an optional gateway.
pub fn check_fixed_address(
    subnet: Subnet,
    gateway: Option<Ipv4Addr>,
) -> Result<(), FixedAddressProblem> {
    if !is_host_address(subnet.address) {
        return Err(FixedAddressProblem::NotAHostAddress);
    }
    // /31 and /32 have no network or broadcast address.
    if subnet.prefix <= 30 {
        if subnet.address == subnet.network() {
            return Err(FixedAddressProblem::NetworkAddress);
        }
        if subnet.address == subnet.broadcast() {
            return Err(FixedAddressProblem::BroadcastAddress);
        }
    }
    if let Some(gateway) = gateway {
        if !is_host_address(gateway) {
            return Err(FixedAddressProblem::GatewayNotAHostAddress);
        }
        if gateway == subnet.address {
            return Err(FixedAddressProblem::GatewayIsTheAddress);
        }
        if subnet.prefix < 32 && !subnet.contains(gateway) {
            return Err(FixedAddressProblem::GatewayOutsideSubnet);
        }
    }
    Ok(())
}

/// An address a PC or a DNS server can have.
pub fn is_host_address(address: Ipv4Addr) -> bool {
    !(address.is_unspecified()
        || address.is_loopback()
        || address.is_multicast()
        || address.is_broadcast()
        || address.octets()[0] >= 240)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subnet(address: [u8; 4], prefix: u8) -> Subnet {
        Subnet {
            address: Ipv4Addr::from(address),
            prefix,
        }
    }

    #[test]
    fn masks_and_prefixes() {
        assert_eq!(mask_from_prefix(24), Ipv4Addr::new(255, 255, 255, 0));
        assert_eq!(mask_from_prefix(20), Ipv4Addr::new(255, 255, 240, 0));
        assert_eq!(mask_from_prefix(0), Ipv4Addr::new(0, 0, 0, 0));
        assert_eq!(mask_from_prefix(32), Ipv4Addr::new(255, 255, 255, 255));
        assert_eq!(prefix_from_mask(Ipv4Addr::new(255, 255, 0, 0)), Some(16));
        assert_eq!(
            prefix_from_mask(Ipv4Addr::new(255, 255, 255, 255)),
            Some(32)
        );
        assert_eq!(prefix_from_mask(Ipv4Addr::new(255, 0, 255, 0)), None);
    }

    #[test]
    fn masks_as_typed() {
        assert_eq!(parse_mask("255.255.255.0"), Some(24));
        assert_eq!(parse_mask(" 24 "), Some(24));
        assert_eq!(parse_mask("/16"), Some(16));
        assert_eq!(parse_mask("33"), None);
        assert_eq!(parse_mask("255.255.0.255"), None);
        assert_eq!(parse_mask("255.255.255"), None);
        assert_eq!(parse_mask(""), None);
    }

    #[test]
    fn subnet_edges() {
        let lan = subnet([192, 168, 1, 23], 24);
        assert_eq!(lan.network(), Ipv4Addr::new(192, 168, 1, 0));
        assert_eq!(lan.broadcast(), Ipv4Addr::new(192, 168, 1, 255));
        assert!(lan.contains(Ipv4Addr::new(192, 168, 1, 1)));
        assert!(!lan.contains(Ipv4Addr::new(192, 168, 2, 1)));
    }

    #[test]
    fn a_usable_fixed_address() {
        let gateway = Some(Ipv4Addr::new(192, 168, 10, 1));
        assert_eq!(
            check_fixed_address(subnet([192, 168, 10, 50], 24), gateway),
            Ok(())
        );
        assert_eq!(
            check_fixed_address(subnet([10, 0, 0, 200], 24), None),
            Ok(())
        );
        assert_eq!(check_fixed_address(subnet([10, 0, 0, 1], 31), None), Ok(()));
    }

    #[test]
    fn fixed_addresses_that_cannot_work() {
        use FixedAddressProblem::*;
        let check = |address, prefix, gateway: Option<[u8; 4]>| {
            check_fixed_address(subnet(address, prefix), gateway.map(Ipv4Addr::from))
        };
        assert_eq!(check([192, 168, 1, 0], 24, None), Err(NetworkAddress));
        assert_eq!(check([192, 168, 1, 255], 24, None), Err(BroadcastAddress));
        assert_eq!(check([127, 0, 0, 1], 8, None), Err(NotAHostAddress));
        assert_eq!(check([224, 0, 0, 5], 24, None), Err(NotAHostAddress));
        assert_eq!(
            check([192, 168, 1, 5], 24, Some([192, 168, 2, 1])),
            Err(GatewayOutsideSubnet)
        );
        assert_eq!(
            check([192, 168, 1, 5], 24, Some([192, 168, 1, 5])),
            Err(GatewayIsTheAddress)
        );
        assert_eq!(
            check([192, 168, 1, 5], 24, Some([0, 0, 0, 0])),
            Err(GatewayNotAHostAddress)
        );
    }
}
