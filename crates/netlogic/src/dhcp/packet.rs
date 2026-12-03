//! DHCP messages on the wire (RFC 2131 and RFC 2132): the BOOTP header and
//! the options after the magic cookie.

use std::net::Ipv4Addr;

pub const SERVER_PORT: u16 = 67;
pub const CLIENT_PORT: u16 = 68;

const MAGIC_COOKIE: [u8; 4] = [99, 130, 83, 99];
const HEADER_LENGTH: usize = 236;
/// The smallest message every client must accept (RFC 2131 section 2).
const MINIMUM_LENGTH: usize = 300;

/// Option codes used by the server.
pub mod option {
    pub const PAD: u8 = 0;
    pub const SUBNET_MASK: u8 = 1;
    pub const ROUTER: u8 = 3;
    pub const DNS_SERVERS: u8 = 6;
    pub const HOSTNAME: u8 = 12;
    pub const DOMAIN_NAME: u8 = 15;
    pub const BROADCAST_ADDRESS: u8 = 28;
    pub const WINS_SERVERS: u8 = 44;
    pub const REQUESTED_ADDRESS: u8 = 50;
    pub const LEASE_TIME: u8 = 51;
    pub const OVERLOAD: u8 = 52;
    pub const MESSAGE_TYPE: u8 = 53;
    pub const SERVER_ID: u8 = 54;
    pub const PARAMETER_REQUEST_LIST: u8 = 55;
    pub const MESSAGE: u8 = 56;
    pub const MAX_MESSAGE_SIZE: u8 = 57;
    pub const RENEWAL_TIME: u8 = 58;
    pub const REBINDING_TIME: u8 = 59;
    pub const CLIENT_ID: u8 = 61;
    pub const END: u8 = 255;
}

/// The DHCP message type (option 53).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageType {
    Discover = 1,
    Offer = 2,
    Request = 3,
    Decline = 4,
    Ack = 5,
    Nak = 6,
    Release = 7,
    Inform = 8,
}

impl MessageType {
    fn from_code(code: u8) -> Option<MessageType> {
        Some(match code {
            1 => MessageType::Discover,
            2 => MessageType::Offer,
            3 => MessageType::Request,
            4 => MessageType::Decline,
            5 => MessageType::Ack,
            6 => MessageType::Nak,
            7 => MessageType::Release,
            8 => MessageType::Inform,
            _ => return None,
        })
    }
}

/// `op`: who sent it.
pub const BOOT_REQUEST: u8 = 1;
pub const BOOT_REPLY: u8 = 2;
/// The broadcast bit of `flags`.
pub const BROADCAST_FLAG: u16 = 0x8000;

/// One DHCP message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packet {
    pub op: u8,
    pub htype: u8,
    pub hlen: u8,
    pub hops: u8,
    pub xid: u32,
    pub secs: u16,
    pub flags: u16,
    pub ciaddr: Ipv4Addr,
    pub yiaddr: Ipv4Addr,
    pub siaddr: Ipv4Addr,
    pub giaddr: Ipv4Addr,
    pub chaddr: [u8; 16],
    pub sname: [u8; 64],
    pub file: [u8; 128],
    /// In the order sent; a code appears once (split options are joined).
    pub options: Vec<(u8, Vec<u8>)>,
}

/// Why a datagram isn't a DHCP message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    TooShort,
    NoMagicCookie,
    BadOption,
}

impl Packet {
    pub fn parse(bytes: &[u8]) -> Result<Packet, ParseError> {
        if bytes.len() < HEADER_LENGTH + MAGIC_COOKIE.len() {
            return Err(ParseError::TooShort);
        }
        if bytes[HEADER_LENGTH..HEADER_LENGTH + 4] != MAGIC_COOKIE {
            return Err(ParseError::NoMagicCookie);
        }
        let address =
            |at: usize| Ipv4Addr::new(bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]);
        let mut packet = Packet {
            op: bytes[0],
            htype: bytes[1],
            hlen: bytes[2],
            hops: bytes[3],
            xid: u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
            secs: u16::from_be_bytes([bytes[8], bytes[9]]),
            flags: u16::from_be_bytes([bytes[10], bytes[11]]),
            ciaddr: address(12),
            yiaddr: address(16),
            siaddr: address(20),
            giaddr: address(24),
            chaddr: bytes[28..44].try_into().expect("16 bytes"),
            sname: bytes[44..108].try_into().expect("64 bytes"),
            file: bytes[108..236].try_into().expect("128 bytes"),
            options: Vec::new(),
        };
        read_options(&bytes[HEADER_LENGTH + 4..], &mut packet.options)?;
        // Option 52 says the file and sname fields hold more options.
        if let Some(overload) = packet
            .option(option::OVERLOAD)
            .and_then(|v| v.first().copied())
        {
            let (file, sname) = (packet.file, packet.sname);
            if overload & 1 != 0 {
                read_options(&file, &mut packet.options)?;
            }
            if overload & 2 != 0 {
                read_options(&sname, &mut packet.options)?;
            }
        }
        Ok(packet)
    }

    /// The bytes to send, padded to the 300-byte minimum.
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(MINIMUM_LENGTH + 64);
        bytes.extend_from_slice(&[self.op, self.htype, self.hlen, self.hops]);
        bytes.extend_from_slice(&self.xid.to_be_bytes());
        bytes.extend_from_slice(&self.secs.to_be_bytes());
        bytes.extend_from_slice(&self.flags.to_be_bytes());
        for address in [self.ciaddr, self.yiaddr, self.siaddr, self.giaddr] {
            bytes.extend_from_slice(&address.octets());
        }
        bytes.extend_from_slice(&self.chaddr);
        bytes.extend_from_slice(&self.sname);
        bytes.extend_from_slice(&self.file);
        bytes.extend_from_slice(&MAGIC_COOKIE);
        for (code, value) in &self.options {
            // Values over 255 bytes are split into several options of the
            // same code (RFC 3396).
            if value.is_empty() {
                bytes.extend_from_slice(&[*code, 0]);
            }
            for piece in value.chunks(255) {
                bytes.push(*code);
                bytes.push(piece.len() as u8);
                bytes.extend_from_slice(piece);
            }
        }
        bytes.push(option::END);
        if bytes.len() < MINIMUM_LENGTH {
            bytes.resize(MINIMUM_LENGTH, option::PAD);
        }
        bytes
    }

    pub fn option(&self, code: u8) -> Option<&[u8]> {
        self.options
            .iter()
            .find(|(c, _)| *c == code)
            .map(|(_, v)| v.as_slice())
    }

    pub fn message_type(&self) -> Option<MessageType> {
        MessageType::from_code(*self.option(option::MESSAGE_TYPE)?.first()?)
    }

    /// An option holding one IPv4 address (e.g. 50, 54).
    pub fn address_option(&self, code: u8) -> Option<Ipv4Addr> {
        let value: [u8; 4] = self.option(code)?.try_into().ok()?;
        Some(Ipv4Addr::from(value))
    }

    /// The client's hardware address, as `AA-BB-CC-DD-EE-FF` for Ethernet.
    pub fn mac(&self) -> String {
        let length = usize::from(self.hlen).clamp(1, 16);
        self.chaddr[..length]
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join("-")
    }

    /// The hostname the client gave (option 12), if it is text.
    pub fn hostname(&self) -> Option<String> {
        let value = self.option(option::HOSTNAME)?;
        let name = std::str::from_utf8(value)
            .ok()?
            .trim_end_matches('\0')
            .trim();
        (!name.is_empty()).then(|| name.to_string())
    }
}

/// Reads options until END, joining repeated codes.
fn read_options(mut bytes: &[u8], into: &mut Vec<(u8, Vec<u8>)>) -> Result<(), ParseError> {
    while let Some((&code, rest)) = bytes.split_first() {
        match code {
            option::PAD => bytes = rest,
            option::END => return Ok(()),
            _ => {
                let (&length, rest) = rest.split_first().ok_or(ParseError::BadOption)?;
                let length = usize::from(length);
                if rest.len() < length {
                    return Err(ParseError::BadOption);
                }
                let value = &rest[..length];
                match into.iter_mut().find(|(c, _)| *c == code) {
                    Some((_, existing)) => existing.extend_from_slice(value),
                    None => into.push((code, value.to_vec())),
                }
                bytes = &rest[length..];
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A DISCOVER as a Windows client sends it.
    pub(crate) fn discover(mac: [u8; 6], xid: u32) -> Packet {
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
                (option::HOSTNAME, b"DESKTOP-7QK2".to_vec()),
                (
                    option::PARAMETER_REQUEST_LIST,
                    vec![1, 3, 6, 15, 31, 33, 43, 44],
                ),
            ],
        }
    }

    #[test]
    fn a_message_survives_encoding_and_parsing() {
        let packet = discover([0x3C, 0x7C, 0x3F, 0x11, 0x22, 0x33], 0x1234_5678);

        let bytes = packet.encode();
        let parsed = Packet::parse(&bytes).unwrap();

        assert_eq!(bytes.len(), 300);
        assert_eq!(parsed, packet);
        assert_eq!(parsed.message_type(), Some(MessageType::Discover));
        assert_eq!(parsed.mac(), "3C-7C-3F-11-22-33");
        assert_eq!(parsed.hostname().as_deref(), Some("DESKTOP-7QK2"));
    }

    #[test]
    fn long_options_are_split_and_joined_again() {
        let mut packet = discover([1, 2, 3, 4, 5, 6], 1);
        packet.options.push((119, vec![b'a'; 300]));

        let bytes = packet.encode();
        let parsed = Packet::parse(&bytes).unwrap();

        assert_eq!(parsed.option(119).unwrap().len(), 300);
    }

    #[test]
    fn options_in_the_file_field_are_read_when_overloaded() {
        let mut packet = discover([1, 2, 3, 4, 5, 6], 1);
        packet.options.push((option::OVERLOAD, vec![1]));
        packet.file[..6].copy_from_slice(&[option::REQUESTED_ADDRESS, 4, 10, 0, 0, 7]);
        packet.file[6] = option::END;

        let parsed = Packet::parse(&packet.encode()).unwrap();

        assert_eq!(
            parsed.address_option(option::REQUESTED_ADDRESS),
            Some(Ipv4Addr::new(10, 0, 0, 7))
        );
    }

    #[test]
    fn rejects_what_is_not_dhcp() {
        assert_eq!(Packet::parse(&[0; 100]), Err(ParseError::TooShort));
        assert_eq!(Packet::parse(&[0; 300]), Err(ParseError::NoMagicCookie));
        let mut truncated = discover([1, 2, 3, 4, 5, 6], 1).encode();
        truncated.truncate(242);
        truncated[241] = 40;
        assert_eq!(Packet::parse(&truncated), Err(ParseError::BadOption));
    }
}
