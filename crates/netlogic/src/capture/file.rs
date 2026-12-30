//! Capture files: written in the classic libpcap format, which tcpdump and
//! Wireshark read, and read in that and the newer pcapng.

use std::io::{self, Read};

use super::link;
use crate::syslog_files::LocalTime;

pub const FILE_HEADER_LENGTH: usize = 24;

/// What a capture file starts with. `link_type` is libpcap's `DLT_` number.
pub fn file_header(link_type: i32, snapshot: u32) -> [u8; FILE_HEADER_LENGTH] {
    // Files number raw IP differently from live captures.
    let link_type = if link_type == link::RAW {
        101
    } else {
        link_type as u32
    };
    let mut header = [0; FILE_HEADER_LENGTH];
    header[0..4].copy_from_slice(&0xA1B2_C3D4u32.to_le_bytes());
    header[4..6].copy_from_slice(&2u16.to_le_bytes());
    header[6..8].copy_from_slice(&4u16.to_le_bytes());
    header[16..20].copy_from_slice(&snapshot.to_le_bytes());
    header[20..24].copy_from_slice(&link_type.to_le_bytes());
    header
}

/// Adds one packet to `file`: its time, its bytes as kept, and how long it
/// was on the wire.
pub fn record(file: &mut Vec<u8>, micros_since_1970: u64, data: &[u8], length: u32) {
    file.extend(((micros_since_1970 / 1_000_000) as u32).to_le_bytes());
    file.extend(((micros_since_1970 % 1_000_000) as u32).to_le_bytes());
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(length.to_le_bytes());
    file.extend(data);
}

/// `capture-2026-12-30-164207.pcap`, for a capture started then; `-2` and
/// so on after it if that name is taken.
pub fn file_name(started: LocalTime, taken: impl Fn(&str) -> bool) -> String {
    let LocalTime {
        year,
        month,
        day,
        hour,
        minute,
        second,
    } = started;
    let base = format!("capture-{year:04}-{month:02}-{day:02}-{hour:02}{minute:02}{second:02}");
    let mut name = format!("{base}.pcap");
    let mut number = 2;
    while taken(&name) {
        name = format!("{base}-{number}.pcap");
        number += 1;
    }
    name
}

/// A packet read from a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPacket {
    /// Libpcap's `DLT_` number.
    pub link_type: i32,
    /// Microseconds since 1970.
    pub time_us: u64,
    /// On the wire.
    pub length: u32,
    pub data: Vec<u8>,
}

/// What [`open`] read.
#[derive(Debug, PartialEq, Eq)]
pub struct Opened {
    pub packets: Vec<StoredPacket>,
    /// There were more packets than asked for.
    pub more: bool,
}

/// No real packet, or pcapng block, is bigger.
const BIGGEST_BLOCK: usize = 16 * 1024 * 1024;

/// Reads the first packets of a capture file: at most this many, and this
/// many bytes of them. A file that ends in the middle of a packet, as one
/// still being written does, gives those before it. Fails with
/// [`io::ErrorKind::InvalidData`] if it is no capture file.
pub fn open(mut file: impl Read, most: usize, most_bytes: usize) -> io::Result<Opened> {
    let mut opened = Opened {
        packets: Vec::new(),
        more: false,
    };
    let mut bytes = 0;
    let mut add = |packet: StoredPacket| {
        bytes += packet.data.len();
        if opened.packets.len() >= most || bytes > most_bytes {
            opened.more = true;
            return false;
        }
        opened.packets.push(packet);
        true
    };
    let mut magic = [0; 4];
    file.read_exact(&mut magic).map_err(|_| not_a_capture())?;
    let read = match u32::from_le_bytes(magic) {
        0xA1B2_C3D4 => pcap(file, false, 1, &mut add),
        0xA1B2_3C4D => pcap(file, false, 1000, &mut add),
        0xD4C3_B2A1 => pcap(file, true, 1, &mut add),
        0x4D3C_B2A1 => pcap(file, true, 1000, &mut add),
        0x0A0D_0D0A => pcapng(file, &mut add),
        _ => return Err(not_a_capture()),
    };
    match read {
        Err(error) if error.kind() != io::ErrorKind::UnexpectedEof => Err(error),
        _ => Ok(opened),
    }
}

fn not_a_capture() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "not a capture file")
}

fn number(data: &[u8], at: usize, big_endian: bool) -> io::Result<u32> {
    let bytes = data
        .get(at..at + 4)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(not_a_capture)?;
    Ok(if big_endian {
        u32::from_be_bytes(bytes)
    } else {
        u32::from_le_bytes(bytes)
    })
}

fn short(data: &[u8], at: usize, big_endian: bool) -> io::Result<u16> {
    let bytes = data
        .get(at..at + 2)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(not_a_capture)?;
    Ok(if big_endian {
        u16::from_be_bytes(bytes)
    } else {
        u16::from_le_bytes(bytes)
    })
}

fn block(file: &mut impl Read, length: usize) -> io::Result<Vec<u8>> {
    if length > BIGGEST_BLOCK {
        return Err(not_a_capture());
    }
    let mut data = vec![0; length];
    file.read_exact(&mut data)?;
    Ok(data)
}

/// The `DLT_` number for one used in files.
fn live_link_type(link_type: u32) -> i32 {
    match link_type {
        // Raw IP, and raw IPv4 and IPv6 alone.
        101 | 228 | 229 => link::RAW,
        other => other as i32,
    }
}

fn pcap(
    mut file: impl Read,
    big_endian: bool,
    per_microsecond: u32,
    add: &mut impl FnMut(StoredPacket) -> bool,
) -> io::Result<()> {
    let header = block(&mut file, FILE_HEADER_LENGTH - 4)?;
    // The upper bits can say how long checksums are.
    let link_type = live_link_type(number(&header, 16, big_endian)? & 0x0FFF_FFFF);
    loop {
        let header = block(&mut file, 16)?;
        let number = |at| number(&header, at, big_endian);
        let packet = StoredPacket {
            link_type,
            time_us: u64::from(number(0)?) * 1_000_000 + u64::from(number(4)? / per_microsecond),
            length: number(12)?,
            data: block(&mut file, number(8)? as usize)?,
        };
        if !add(packet) {
            return Ok(());
        }
    }
}

/// An interface of a pcapng file: its link type, how much is kept of each
/// packet, and its clock's ticks per second.
struct NgInterface {
    link_type: i32,
    snapshot: u32,
    ticks: u128,
}

fn pcapng(mut file: impl Read, add: &mut impl FnMut(StoredPacket) -> bool) -> io::Result<()> {
    const SECTION: u32 = 0x0A0D_0D0A;
    let mut kind = SECTION;
    let mut big_endian = false;
    let mut interfaces: Vec<NgInterface> = Vec::new();
    loop {
        let mut length = block(&mut file, 4)?;
        let mut body = Vec::new();
        if kind == SECTION {
            // Only now is the byte order known, for the length before it too.
            body = block(&mut file, 4)?;
            big_endian = match body[..] {
                [0x1A, 0x2B, 0x3C, 0x4D] => true,
                [0x4D, 0x3C, 0x2B, 0x1A] => false,
                _ => return Err(not_a_capture()),
            };
            interfaces.clear();
        }
        let total = number(&length, 0, big_endian)? as usize;
        length.clear();
        // Type, length and the length again at the end.
        let rest = total
            .checked_sub(12 + body.len())
            .ok_or_else(not_a_capture)?;
        body.extend(block(&mut file, rest)?);
        block(&mut file, 4)?;
        let number_at = |at| number(&body, at, big_endian);
        let packet = match kind {
            1 => {
                interfaces.push(NgInterface {
                    link_type: live_link_type(short(&body, 0, big_endian)?.into()),
                    snapshot: number_at(4)?,
                    ticks: ticks(&body[8..], big_endian),
                });
                None
            }
            // An enhanced packet.
            6 => {
                let interface = interfaces
                    .get(number_at(0)? as usize)
                    .ok_or_else(not_a_capture)?;
                let ticks = u128::from(number_at(4)?) << 32 | u128::from(number_at(8)?);
                let kept = number_at(12)? as usize;
                Some(StoredPacket {
                    link_type: interface.link_type,
                    time_us: (ticks * 1_000_000 / interface.ticks) as u64,
                    length: number_at(16)?,
                    data: body
                        .get(20..)
                        .and_then(|data| data.get(..kept))
                        .ok_or_else(not_a_capture)?
                        .to_vec(),
                })
            }
            // A simple packet: no time, and always the first interface's.
            3 => {
                let interface = interfaces.first().ok_or_else(not_a_capture)?;
                let length = number_at(0)?;
                let kept = match interface.snapshot {
                    0 => length,
                    snapshot => length.min(snapshot),
                } as usize;
                Some(StoredPacket {
                    link_type: interface.link_type,
                    time_us: 0,
                    length,
                    data: body[4..].iter().take(kept).copied().collect(),
                })
            }
            _ => None,
        };
        if let Some(packet) = packet
            && !add(packet)
        {
            return Ok(());
        }
        let next = block(&mut file, 4)?;
        // A section header reads the same in both byte orders.
        kind = number(&next, 0, big_endian)?;
    }
}

/// How finely an interface's clock ticks, from its options (by default in
/// microseconds).
fn ticks(options: &[u8], big_endian: bool) -> u128 {
    const RESOLUTION: u16 = 9;
    let mut at = 0;
    while let (Ok(code), Ok(length)) = (
        short(options, at, big_endian),
        short(options, at + 2, big_endian),
    ) {
        if code == 0 {
            break;
        }
        if code == RESOLUTION
            && let Some(&power) = options.get(at + 4)
        {
            let exponent = u32::from(power & 0x7F);
            let base: u128 = if power & 0x80 != 0 { 2 } else { 10 };
            // Finer than any clock would overflow.
            return base
                .checked_pow(exponent)
                .filter(|ticks| *ticks <= 1 << 64)
                .unwrap_or(1_000_000);
        }
        at += 4 + usize::from(length).next_multiple_of(4);
    }
    1_000_000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_what_tcpdump_and_wireshark_expect() {
        let mut file = file_header(link::ETHERNET, 262_144).to_vec();
        record(&mut file, 1_767_225_600_000_250, &[1, 2, 3], 60);

        assert_eq!(
            file,
            [
                0xD4, 0xC3, 0xB2, 0xA1, 2, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, // magic, 2.4
                0, 0, 4, 0, 1, 0, 0, 0, // 262144 bytes each, Ethernet
                0x00, 0xB9, 0x55, 0x69, 250, 0, 0, 0, 3, 0, 0, 0, 60, 0, 0, 0, 1, 2, 3
            ]
        );
    }

    #[test]
    fn raw_ip_gets_the_number_files_use() {
        assert_eq!(file_header(link::RAW, 96)[20..24], 101u32.to_le_bytes());
    }

    #[test]
    fn a_name_already_taken_gets_a_number() {
        let at = LocalTime {
            year: 2026,
            month: 12,
            day: 30,
            hour: 16,
            minute: 42,
            second: 7,
        };
        assert_eq!(file_name(at, |_| false), "capture-2026-12-30-164207.pcap");
        assert_eq!(
            file_name(at, |name| !name.ends_with("-3.pcap")),
            "capture-2026-12-30-164207-3.pcap"
        );
    }

    #[test]
    fn reads_back_what_it_wrote_and_stops_when_told() {
        let mut file = file_header(link::RAW, 262_144).to_vec();
        record(&mut file, 1_767_225_600_000_250, &[1, 2, 3], 60);
        record(&mut file, 1_767_225_601_000_000, &[4], 1);

        let opened = open(&file[..], 10, 1000).unwrap();
        assert!(!opened.more);
        assert_eq!(opened.packets.len(), 2);
        assert_eq!(
            opened.packets[0],
            StoredPacket {
                link_type: link::RAW,
                time_us: 1_767_225_600_000_250,
                length: 60,
                data: vec![1, 2, 3],
            }
        );
        assert!(open(&file[..], 1, 1000).unwrap().more);
        assert!(open(&file[..], 10, 3).unwrap().more);
        // Still being written.
        let part = open(&file[..file.len() - 1], 10, 1000).unwrap();
        assert_eq!(part.packets.len(), 1);
    }

    fn ng_block(kind: u32, body: &[u8], big_endian: bool) -> Vec<u8> {
        let number = |n: u32| {
            if big_endian {
                n.to_be_bytes()
            } else {
                n.to_le_bytes()
            }
        };
        let mut body = body.to_vec();
        body.resize(body.len().next_multiple_of(4), 0);
        let length = number(12 + body.len() as u32);
        [&number(kind)[..], &length, &body, &length].concat()
    }

    #[test]
    fn reads_pcapng_in_either_byte_order_with_a_fine_clock() {
        for big_endian in [false, true] {
            let n = |n: u32| {
                if big_endian {
                    n.to_be_bytes()
                } else {
                    n.to_le_bytes()
                }
            };
            let s = |n: u16| {
                if big_endian {
                    n.to_be_bytes()
                } else {
                    n.to_le_bytes()
                }
            };
            let section = [&n(0x1A2B_3C4D)[..], &s(1), &s(0), &[0xFF; 8]].concat();
            // Ethernet, ticking in nanoseconds.
            let interface = [
                &s(1)[..],
                &s(0),
                &n(0),
                &s(9),
                &s(1),
                &[9, 0, 0, 0],
                &s(0),
                &s(0),
            ]
            .concat();
            let ticks: u64 = 1_767_225_600_000_250_999;
            let packet = [
                &n(0)[..],
                &n((ticks >> 32) as u32),
                &n(ticks as u32),
                &n(3),
                &n(60),
                &[1, 2, 3],
            ]
            .concat();
            let file = [
                ng_block(0x0A0D_0D0A, &section, big_endian),
                ng_block(1, &interface, big_endian),
                ng_block(5, &[0; 12], big_endian), // statistics: skipped
                ng_block(6, &packet, big_endian),
            ]
            .concat();

            let opened = open(&file[..], 10, 1000).unwrap();
            assert_eq!(
                opened.packets,
                [StoredPacket {
                    link_type: link::ETHERNET,
                    time_us: 1_767_225_600_000_250,
                    length: 60,
                    data: vec![1, 2, 3],
                }]
            );
            for length in 0..file.len() {
                let _ = open(&file[..length], 10, 1000);
            }
        }
    }

    #[test]
    fn refuses_other_files_and_impossible_sizes() {
        for file in [
            &b""[..],
            b"MZ\x90\x00 not a capture",
            b"\x0A\x0D\x0D\x0A\x1C\0\0\0abcd",
        ] {
            let error = open(file, 10, 1000).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        }
        let mut file = file_header(link::ETHERNET, 96).to_vec();
        file.extend([0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0]);
        assert!(open(&file[..], 10, 1000).is_err());
    }
}
