//! TFTP (RFC 1350) with the option extension (RFC 2347): block size
//! (RFC 2348), timeout and transfer size (RFC 2349). The packets, what a
//! server agrees to, and which file names are safe to serve.

pub const PORT: u16 = 69;
/// The block size without options.
pub const DEFAULT_BLOCK_SIZE: usize = 512;
/// The largest block size agreed: a block still fits one Ethernet frame.
pub const MAX_BLOCK_SIZE: usize = 1468;
/// Seconds to wait for an answer before sending again, without options.
pub const DEFAULT_TIMEOUT_SECONDS: u8 = 1;

/// Error codes (RFC 1350 section 5, RFC 2347).
pub mod error {
    pub const NOT_DEFINED: u16 = 0;
    pub const FILE_NOT_FOUND: u16 = 1;
    pub const ACCESS_VIOLATION: u16 = 2;
    pub const DISK_FULL: u16 = 3;
    pub const ILLEGAL_OPERATION: u16 = 4;
    pub const UNKNOWN_TRANSFER: u16 = 5;
    pub const FILE_EXISTS: u16 = 6;
}

/// Read or write request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// RRQ: the client downloads.
    Read,
    /// WRQ: the client uploads.
    Write,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Packet {
    Request {
        direction: Direction,
        file: String,
        /// `octet` or `netascii`, lower case.
        mode: String,
        /// Option names lower case, in the order sent.
        options: Vec<(String, String)>,
    },
    Data {
        block: u16,
        data: Vec<u8>,
    },
    Ack {
        block: u16,
    },
    Error {
        code: u16,
        message: String,
    },
    OptionAck {
        options: Vec<(String, String)>,
    },
}

impl Packet {
    pub fn parse(bytes: &[u8]) -> Option<Packet> {
        let (opcode, rest) = (
            u16::from_be_bytes([*bytes.first()?, *bytes.get(1)?]),
            &bytes[2..],
        );
        let block = || Some(u16::from_be_bytes([*rest.first()?, *rest.get(1)?]));
        Some(match opcode {
            1 | 2 => {
                let mut fields = strings(rest)?.into_iter();
                let file = fields.next()?;
                let mode = fields.next()?.to_ascii_lowercase();
                let mut options = Vec::new();
                while let (Some(name), Some(value)) = (fields.next(), fields.next()) {
                    options.push((name.to_ascii_lowercase(), value));
                }
                Packet::Request {
                    direction: if opcode == 1 {
                        Direction::Read
                    } else {
                        Direction::Write
                    },
                    file,
                    mode,
                    options,
                }
            }
            3 => Packet::Data {
                block: block()?,
                data: rest[2..].to_vec(),
            },
            4 => Packet::Ack { block: block()? },
            5 => Packet::Error {
                code: block()?,
                message: strings(&rest[2..])
                    .and_then(|s| s.into_iter().next())
                    .unwrap_or_default(),
            },
            6 => {
                let fields = strings(rest)?;
                Packet::OptionAck {
                    options: fields
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|[name, value]| (name.to_ascii_lowercase(), value.clone()))
                        .collect(),
                }
            }
            _ => return None,
        })
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        let text = |bytes: &mut Vec<u8>, s: &str| {
            bytes.extend_from_slice(s.as_bytes());
            bytes.push(0);
        };
        match self {
            Packet::Request {
                direction,
                file,
                mode,
                options,
            } => {
                bytes.extend_from_slice(match direction {
                    Direction::Read => &[0, 1],
                    Direction::Write => &[0, 2],
                });
                text(&mut bytes, file);
                text(&mut bytes, mode);
                for (name, value) in options {
                    text(&mut bytes, name);
                    text(&mut bytes, value);
                }
            }
            Packet::Data { block, data } => {
                bytes.extend_from_slice(&[0, 3]);
                bytes.extend_from_slice(&block.to_be_bytes());
                bytes.extend_from_slice(data);
            }
            Packet::Ack { block } => {
                bytes.extend_from_slice(&[0, 4]);
                bytes.extend_from_slice(&block.to_be_bytes());
            }
            Packet::Error { code, message } => {
                bytes.extend_from_slice(&[0, 5]);
                bytes.extend_from_slice(&code.to_be_bytes());
                text(&mut bytes, message);
            }
            Packet::OptionAck { options } => {
                bytes.extend_from_slice(&[0, 6]);
                for (name, value) in options {
                    text(&mut bytes, name);
                    text(&mut bytes, value);
                }
            }
        }
        bytes
    }
}

/// The NUL-terminated strings in `bytes`; `None` if the last isn't ended.
fn strings(bytes: &[u8]) -> Option<Vec<String>> {
    if bytes.is_empty() {
        return Some(Vec::new());
    }
    if *bytes.last()? != 0 {
        return None;
    }
    Some(
        bytes[..bytes.len() - 1]
            .split(|&b| b == 0)
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect(),
    )
}

/// What the server agreed to for one transfer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agreed {
    pub block_size: usize,
    pub timeout_seconds: u8,
    /// The options to confirm in an OACK; empty when none were agreed, so
    /// the transfer starts as plain RFC 1350.
    pub confirmed: Vec<(String, String)>,
}

/// Agrees to the options a client asked for. `file_size` is the size of
/// the file to send (downloads).
pub fn agree(requested: &[(String, String)], file_size: Option<u64>) -> Agreed {
    let mut agreed = Agreed {
        block_size: DEFAULT_BLOCK_SIZE,
        timeout_seconds: DEFAULT_TIMEOUT_SECONDS,
        confirmed: Vec::new(),
    };
    for (name, value) in requested {
        match name.as_str() {
            "blksize" => {
                if let Ok(size) = value.parse::<usize>()
                    && size >= 8
                {
                    agreed.block_size = size.min(MAX_BLOCK_SIZE);
                    agreed
                        .confirmed
                        .push((name.clone(), agreed.block_size.to_string()));
                }
            }
            "timeout" => {
                if let Ok(seconds) = value.parse::<u8>()
                    && (1..=LONGEST_TIMEOUT_SECONDS).contains(&seconds)
                {
                    agreed.timeout_seconds = seconds;
                    agreed.confirmed.push((name.clone(), seconds.to_string()));
                }
            }
            "tsize" => {
                // Downloads: the size of the file. Uploads: the size the
                // client announced, echoed back.
                let size = file_size.map(|s| s.to_string()).unwrap_or(value.clone());
                if size.parse::<u64>().is_ok() {
                    agreed.confirmed.push((name.clone(), size));
                }
            }
            _ => {}
        }
    }
    agreed
}

/// A client may not have the server wait longer than this for each answer:
/// one that went away would hold its transfer for many minutes.
const LONGEST_TIMEOUT_SECONDS: u8 = 30;

/// Why a requested file name can't be served.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnsafeName;

/// The parts of a requested file name, checked to stay inside the root
/// folder: `/` and `\` both separate folders, a leading separator is
/// ignored, and `..`, drive letters, streams (`:`) and characters Windows
/// doesn't allow are refused.
pub fn safe_path(requested: &str) -> Result<Vec<String>, UnsafeName> {
    let parts: Vec<String> = requested
        .split(['/', '\\'])
        .filter(|part| !part.is_empty() && *part != ".")
        .map(str::to_string)
        .collect();
    if parts.is_empty() {
        return Err(UnsafeName);
    }
    if !parts.iter().all(|part| safe_part(part)) {
        return Err(UnsafeName);
    }
    Ok(parts)
}

/// Whether one folder or file name can be used under the root folder: not
/// `..`, no drive letters or streams (`:`), no characters or device names
/// Windows doesn't allow, not ending in a dot or space.
pub fn safe_part(part: &str) -> bool {
    let forbidden = |c: char| c < ' ' || "<>:\"|?*/\\".contains(c);
    let stem = part.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit());
    !(part.is_empty()
        || part == ".."
        || part.chars().any(forbidden)
        || part.ends_with('.')
        || part.ends_with(' ')
        || reserved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(n, v)| (n.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn a_read_request_with_options_is_parsed() {
        let bytes = b"\x00\x01pxelinux.0\x00OCTET\x00BLKSIZE\x001456\x00tsize\x000\x00";

        assert_eq!(
            Packet::parse(bytes),
            Some(Packet::Request {
                direction: Direction::Read,
                file: "pxelinux.0".into(),
                mode: "octet".into(),
                options: options(&[("blksize", "1456"), ("tsize", "0")]),
            })
        );
    }

    #[test]
    fn a_very_long_timeout_is_not_agreed_to() {
        let agreed = agree(&options(&[("timeout", "255")]), None);

        assert_eq!(agreed.timeout_seconds, DEFAULT_TIMEOUT_SECONDS);
        assert!(agreed.confirmed.is_empty());
    }

    #[test]
    fn every_packet_survives_encoding_and_parsing() {
        for packet in [
            Packet::Request {
                direction: Direction::Write,
                file: "cfg/switch1.cfg".into(),
                mode: "octet".into(),
                options: vec![],
            },
            Packet::Data {
                block: 65535,
                data: vec![1, 2, 3],
            },
            Packet::Data {
                block: 7,
                data: vec![],
            },
            Packet::Ack { block: 0 },
            Packet::Error {
                code: error::FILE_NOT_FOUND,
                message: "File not found".into(),
            },
            Packet::OptionAck {
                options: options(&[("blksize", "1468"), ("tsize", "1048576")]),
            },
        ] {
            assert_eq!(Packet::parse(&packet.encode()), Some(packet));
        }
    }

    #[test]
    fn rejects_what_is_not_tftp() {
        assert_eq!(Packet::parse(&[]), None);
        assert_eq!(Packet::parse(&[0, 9, 0, 0]), None);
        assert_eq!(Packet::parse(b"\x00\x01no-end"), None);
        assert_eq!(Packet::parse(&[0, 4, 1]), None);
    }

    #[test]
    fn agrees_to_block_size_timeout_and_transfer_size() {
        let agreed = agree(
            &options(&[("blksize", "8192"), ("timeout", "3"), ("tsize", "0")]),
            Some(4_194_304),
        );

        assert_eq!(agreed.block_size, MAX_BLOCK_SIZE);
        assert_eq!(agreed.timeout_seconds, 3);
        assert_eq!(
            agreed.confirmed,
            options(&[("blksize", "1468"), ("timeout", "3"), ("tsize", "4194304")])
        );
    }

    #[test]
    fn an_upload_gets_its_announced_size_back() {
        let agreed = agree(&options(&[("tsize", "2048")]), None);

        assert_eq!(agreed.confirmed, options(&[("tsize", "2048")]));
    }

    #[test]
    fn unknown_or_bad_options_are_left_out() {
        let agreed = agree(
            &options(&[("blksize", "4"), ("windowsize", "8"), ("timeout", "0")]),
            None,
        );

        assert_eq!(agreed.block_size, DEFAULT_BLOCK_SIZE);
        assert!(agreed.confirmed.is_empty());
    }

    #[test]
    fn file_names_stay_inside_the_root() {
        assert_eq!(safe_path("pxelinux.0"), Ok(vec!["pxelinux.0".into()]));
        assert_eq!(
            safe_path("/pxelinux.cfg/default"),
            Ok(vec!["pxelinux.cfg".into(), "default".into()])
        );
        assert_eq!(
            safe_path("firmware\\c9300.bin"),
            Ok(vec!["firmware".into(), "c9300.bin".into()])
        );
        for bad in [
            "../secret.txt",
            "a/../../b",
            "C:\\Windows\\win.ini",
            "file.txt:stream",
            "",
            "/",
            "NUL",
            "con.txt",
            "COM1",
            "trailing.",
            "a|b",
        ] {
            assert_eq!(safe_path(bad), Err(UnsafeName), "{bad}");
        }
        assert!(safe_path("COM10.bin").is_ok());
    }
}
