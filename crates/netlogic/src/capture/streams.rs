//! Conversations: which one each TCP or UDP packet belongs to, what looks
//! wrong in it, and the data that went back and forth.

use std::collections::{BTreeMap, HashMap};
use std::net::IpAddr;

use super::decode::{Facts, flag};

/// A conversation: counted from 0, TCP and UDP apart, as Wireshark does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Stream {
    pub tcp: bool,
    pub number: u32,
}

/// What stands out about a TCP packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Note {
    /// Data that was sent before.
    Retransmission,
    /// Data that arrived just after what follows it.
    OutOfOrder,
    /// Data before this was not captured: lost, or missed by the capture.
    MissingBefore,
    /// The same acknowledgment again: the receiver may be missing data.
    DuplicateAck,
    /// The receiver can take no more for now.
    ZeroWindow,
    KeepAlive,
    /// The connection was refused or cut off.
    Reset,
}

type Endpoint = (IpAddr, u16);

/// How soon data counts as out of order rather than sent again.
const REORDERED_WITHIN_US: u64 = 3_000;

/// How soon after the receiver asked for it again data counts as sent again
/// because of that.
const ANSWERED_WITHIN_US: u64 = 20_000;

/// What [`Tracker::track`] finds out about a packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tracked {
    pub stream: Option<Stream>,
    pub note: Option<Note>,
    /// The protocol whose data goes on in this packet, which doesn't show it
    /// itself: most of a TLS record's packets, or of a web page's.
    pub goes_on: Option<&'static str>,
}

/// Tells conversations apart, given their packets in order.
#[derive(Default)]
pub struct Tracker {
    conversations: HashMap<(bool, Endpoint, Endpoint), Conversation>,
    tcp: u32,
    udp: u32,
}

struct Conversation {
    number: u32,
    /// The protocol its data was last seen to be.
    application: Option<&'static str>,
    /// From the lower endpoint, and from the higher one.
    sides: [Side; 2],
}

#[derive(Default, Clone, Copy)]
struct Side {
    /// The sequence number of the data to come, once known.
    next: Option<u32>,
    /// When data was last found missing.
    gap_at: Option<u64>,
    /// The last acknowledgment, its window, and whether it was sent alone.
    acknowledged: Option<(u32, u16)>,
    /// How often the last acknowledgment was repeated, and when it last was.
    repeated: (u32, u64),
    /// Its last packet was a keep-alive.
    kept_alive: bool,
    first: Option<u32>,
}

/// Whether sequence number `a` comes before `b`; they wrap around.
fn before(a: u32, b: u32) -> bool {
    (a.wrapping_sub(b) as i32) < 0
}

impl Tracker {
    pub fn track(&mut self, facts: &Facts, time_us: u64) -> Tracked {
        let (Some((source, destination)), Some(ports)) = (facts.addresses, &facts.ports) else {
            return Tracked::default();
        };
        let from = (source, ports.source);
        let to = (destination, ports.destination);
        let side = usize::from(from > to);
        let key = (ports.tcp.is_some(), from.min(to), from.max(to));
        let opening = ports
            .tcp
            .filter(|tcp| tcp.flags & (flag::SYN | flag::ACK) == flag::SYN)
            .map(|tcp| tcp.sequence);
        // The same ports used again for a new connection.
        if let Some(sequence) = opening
            && let Some(known) = self.conversations.get(&key)
            && known.sides[side].first != Some(sequence)
        {
            self.conversations.remove(&key);
        }
        let count = if ports.tcp.is_some() {
            &mut self.tcp
        } else {
            &mut self.udp
        };
        let conversation = self.conversations.entry(key).or_insert_with(|| {
            let number = *count;
            *count += 1;
            Conversation {
                number,
                application: None,
                sides: Default::default(),
            }
        });
        let stream = Stream {
            tcp: ports.tcp.is_some(),
            number: conversation.number,
        };
        let Some(tcp) = ports.tcp else {
            return Tracked {
                stream: Some(stream),
                ..Tracked::default()
            };
        };

        let goes_on = match facts.protocols.last() {
            // A single byte is a keep-alive.
            Some(&"TCP") if ports.length > 1 => conversation.application,
            Some(&known @ ("TLS" | "HTTP")) => {
                conversation.application = Some(known);
                None
            }
            _ => None,
        };
        let other = conversation.sides[1 - side];
        let own = &mut conversation.sides[side];
        let opens_or_ends = tcp.flags & (flag::SYN | flag::FIN) != 0;
        let length = ports.length + u32::from(opens_or_ends);
        let end = tcp.sequence.wrapping_add(length);
        own.first.get_or_insert(tcp.sequence);
        let mut note = None;
        match own.next {
            _ if tcp.flags & flag::RST != 0 => note = Some(Note::Reset),
            Some(next)
                if ports.length <= 1
                    && !opens_or_ends
                    && tcp.sequence.wrapping_add(1) == next
                    && tcp.flags & flag::ACK != 0 =>
            {
                note = Some(Note::KeepAlive);
            }
            Some(next) if length > 0 && before(tcp.sequence, next) => {
                let soon = own
                    .gap_at
                    .is_some_and(|gap| time_us.saturating_sub(gap) <= REORDERED_WITHIN_US);
                // The other side has asked for just this, twice or more.
                let asked = other.acknowledged.is_some_and(|(a, _)| a == tcp.sequence)
                    && other.repeated.0 >= 2
                    && time_us.saturating_sub(other.repeated.1) <= ANSWERED_WITHIN_US;
                note = Some(if soon && !asked {
                    Note::OutOfOrder
                } else {
                    Note::Retransmission
                });
            }
            Some(next) if before(next, tcp.sequence) => {
                note = Some(Note::MissingBefore);
                own.gap_at = Some(time_us);
            }
            _ => {}
        }
        if tcp.flags & flag::ACK != 0 {
            let acknowledged = (tcp.acknowledged, tcp.window);
            let again = own.acknowledged == Some(acknowledged);
            if note.is_none()
                && again
                && length == 0
                // Not the answer to a keep-alive.
                && !other.kept_alive
            {
                note = Some(Note::DuplicateAck);
                own.repeated = (own.repeated.0 + 1, time_us);
            } else if own.acknowledged.is_none_or(|(a, _)| a != tcp.acknowledged) {
                own.repeated = (0, 0);
            }
            own.acknowledged = Some(acknowledged);
        }
        if note.is_none() && tcp.window == 0 && tcp.flags & (flag::SYN | flag::RST) == 0 {
            note = Some(Note::ZeroWindow);
        }
        own.kept_alive = note == Some(Note::KeepAlive);
        if own.next.is_none_or(|next| before(next, end)) {
            own.next = Some(end);
        }
        Tracked {
            stream: Some(stream),
            note,
            goes_on,
        }
    }
}

/// A stretch of a conversation's data from one side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// From the side whose packet came first.
    pub first_side: bool,
    pub data: Vec<u8>,
}

/// The data of one conversation, given its packets in order: what each side
/// sent, once and in order, up to `most` bytes. The bool is whether there
/// was more.
pub fn follow<'a>(
    packets: impl Iterator<Item = (&'a Facts, &'a [u8])>,
    most: usize,
) -> (Vec<Part>, bool) {
    let mut parts: Vec<Part> = Vec::new();
    let mut total = 0;
    let mut first: Option<Endpoint> = None;
    // For TCP, by side: the next sequence number, and data waiting for what
    // comes before it.
    let mut next: [Option<u32>; 2] = [None, None];
    let mut waiting: [BTreeMap<u32, Vec<u8>>; 2] = Default::default();
    let mut more = false;
    let mut add = |first_side: bool, data: &[u8]| {
        let room = most - total;
        if data.len() > room {
            more = true;
        }
        let data = &data[..data.len().min(room)];
        total += data.len();
        if data.is_empty() {
            return;
        }
        match parts.last_mut() {
            Some(last) if last.first_side == first_side => last.data.extend(data),
            _ => parts.push(Part {
                first_side,
                data: data.to_vec(),
            }),
        }
    };
    for (facts, packet) in packets {
        let (Some((source, _)), Some(ports)) = (facts.addresses, &facts.ports) else {
            continue;
        };
        let from = (source, ports.source);
        let first_side = *first.get_or_insert(from) == from;
        let data = packet.get(ports.data.clone()).unwrap_or_default();
        let Some(tcp) = ports.tcp else {
            add(first_side, data);
            continue;
        };
        let side = usize::from(!first_side);
        if tcp.flags & flag::SYN != 0 {
            next[side] = Some(tcp.sequence.wrapping_add(1));
            continue;
        }
        if data.is_empty() {
            continue;
        }
        let expected = *next[side].get_or_insert(tcp.sequence);
        if before(expected, tcp.sequence) {
            waiting[side].insert(tcp.sequence, data.to_vec());
            // The gap may never be filled: go on without it after a while.
            if waiting[side].len() < 64 {
                continue;
            }
        } else {
            let old = expected.wrapping_sub(tcp.sequence) as usize;
            if let Some(new) = data.get(old..).filter(|new| !new.is_empty()) {
                add(first_side, new);
                next[side] = Some(expected.wrapping_add(new.len() as u32));
            }
        }
        flush(&mut waiting[side], &mut next[side], false, |data| {
            add(first_side, data);
        });
    }
    for side in 0..2 {
        flush(&mut waiting[side], &mut next[side], true, |data| {
            add(side == 0, data);
        });
    }
    (parts, more)
}

/// Gives the waiting data that now follows on; all of it if `rest` or once
/// too much waits.
fn flush(
    waiting: &mut BTreeMap<u32, Vec<u8>>,
    next: &mut Option<u32>,
    rest: bool,
    mut give: impl FnMut(&[u8]),
) {
    while let Some(expected) = *next {
        // The earliest, by sequence number that may have wrapped around.
        let Some(&sequence) = waiting
            .keys()
            .min_by_key(|sequence| sequence.wrapping_sub(expected) as i32)
        else {
            return;
        };
        if before(expected, sequence) && !rest && waiting.len() < 64 {
            return;
        }
        let data = waiting.remove(&sequence).unwrap_or_default();
        let old = if before(sequence, expected) {
            expected.wrapping_sub(sequence) as usize
        } else {
            0
        };
        if let Some(new) = data.get(old..).filter(|new| !new.is_empty()) {
            give(new);
            *next = Some(sequence.wrapping_add(data.len() as u32));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::decode::{Ports, Tcp};
    use super::*;

    /// From the client (port 5000) or the server (port 80).
    fn segment(client: bool, sequence: u32, flags: u8, data: &[u8]) -> (Facts, Vec<u8>) {
        let (a, b): (IpAddr, IpAddr) = ([10, 0, 0, 2].into(), [10, 0, 0, 1].into());
        let facts = Facts {
            addresses: Some(if client { (a, b) } else { (b, a) }),
            ports: Some(Ports {
                source: if client { 5000 } else { 80 },
                destination: if client { 80 } else { 5000 },
                data: 0..data.len(),
                length: data.len() as u32,
                tcp: Some(Tcp {
                    sequence,
                    acknowledged: 1,
                    flags,
                    window: 1000,
                }),
            }),
            ..Facts::default()
        };
        (facts, data.to_vec())
    }

    fn notes(packets: &[((Facts, Vec<u8>), u64)]) -> Vec<Option<Note>> {
        let mut tracker = Tracker::default();
        packets
            .iter()
            .map(|((facts, _), at)| tracker.track(facts, *at).note)
            .collect()
    }

    fn text(parts: Vec<Part>) -> Vec<(bool, String)> {
        parts
            .into_iter()
            .map(|p| (p.first_side, String::from_utf8(p.data).unwrap()))
            .collect()
    }

    #[test]
    fn both_directions_are_one_conversation_and_reused_ports_another() {
        let mut tracker = Tracker::default();
        let mut number =
            |packet: (Facts, Vec<u8>)| tracker.track(&packet.0, 0).stream.unwrap().number;
        assert_eq!(number(segment(true, 100, flag::SYN, b"")), 0);
        assert_eq!(number(segment(false, 500, flag::SYN | flag::ACK, b"")), 0);
        assert_eq!(number(segment(true, 101, flag::ACK, b"hi")), 0);
        assert_eq!(number(segment(true, 9000, flag::SYN, b"")), 1);
    }

    #[test]
    fn data_sent_again_missing_or_out_of_order_is_noted() {
        assert_eq!(
            notes(&[
                (segment(true, 100, flag::ACK, b"0123456789"), 0),
                (segment(true, 100, flag::ACK, b"0123456789"), 200_000),
                (segment(true, 110, flag::ACK, b"0123456789"), 200_100),
                (segment(true, 130, flag::ACK, b"0123456789"), 200_200),
                (segment(true, 120, flag::ACK, b"0123456789"), 200_300),
                (segment(true, 140, flag::RST, b""), 200_400),
            ]),
            [
                None,
                Some(Note::Retransmission),
                None,
                Some(Note::MissingBefore),
                Some(Note::OutOfOrder),
                Some(Note::Reset),
            ]
        );
    }

    #[test]
    fn the_same_acknowledgment_again_is_noted_but_not_after_a_keep_alive() {
        assert_eq!(
            notes(&[
                (segment(true, 100, flag::ACK, b""), 10),
                (segment(true, 100, flag::ACK, b""), 20),
            ]),
            [None, Some(Note::DuplicateAck)]
        );
        assert_eq!(
            notes(&[
                (segment(false, 1, flag::ACK, b"01"), 0),
                (segment(true, 100, flag::ACK, b""), 10),
                (segment(false, 2, flag::ACK, b""), 60_000_000),
                (segment(true, 100, flag::ACK, b""), 60_000_010),
            ]),
            [None, None, Some(Note::KeepAlive), None]
        );
    }

    #[test]
    fn data_asked_for_twice_was_sent_again_not_late() {
        assert_eq!(
            notes(&[
                (segment(false, 1, flag::ACK, b"0123456789"), 0),
                (segment(false, 21, flag::ACK, b"0123456789"), 100),
                (segment(true, 100, flag::ACK, b""), 200),
                (segment(true, 100, flag::ACK, b""), 300),
                (segment(true, 100, flag::ACK, b""), 400),
                (segment(false, 1, flag::ACK, b"0123456789"), 500),
            ]),
            [
                None,
                Some(Note::MissingBefore),
                None,
                Some(Note::DuplicateAck),
                Some(Note::DuplicateAck),
                Some(Note::Retransmission),
            ]
        );
    }

    #[test]
    fn later_data_belongs_to_the_protocol_before_it() {
        let mut tracker = Tracker::default();
        let mut goes_on = |client, sequence, data: &[u8], protocol| {
            let mut packet = segment(client, sequence, flag::ACK, data);
            packet.0.protocols = vec!["IPv4", "TCP"];
            packet.0.protocols.extend(protocol);
            tracker.track(&packet.0, 0).goes_on
        };
        assert_eq!(goes_on(true, 1, b"early", None), None);
        assert_eq!(goes_on(true, 6, b"hello", Some("TLS")), None);
        assert_eq!(goes_on(false, 1, b"more of a record", None), Some("TLS"));
        assert_eq!(goes_on(true, 11, b"", None), None);
        assert_eq!(goes_on(true, 10, b"o", None), None, "a keep-alive");
    }

    #[test]
    fn a_probe_for_an_idle_connection_is_a_keep_alive() {
        assert_eq!(
            notes(&[
                (segment(true, 100, flag::ACK, b"01"), 0),
                (segment(true, 101, flag::ACK, b""), 60_000_000),
            ])[1],
            Some(Note::KeepAlive)
        );
    }

    #[test]
    fn follows_a_conversation_once_and_in_order() {
        let packets = [
            segment(true, 99, flag::SYN, b""),
            segment(false, 499, flag::SYN | flag::ACK, b""),
            segment(true, 100, flag::ACK, b"GET "),
            segment(true, 100, flag::ACK, b"GET "),
            segment(true, 106, flag::ACK, b"x\n"),
            segment(true, 104, flag::ACK, b"/ "),
            segment(false, 500, flag::ACK, b"OK"),
        ];
        let (parts, more) = follow(packets.iter().map(|(f, d)| (f, d.as_slice())), 1000);
        assert_eq!(
            text(parts),
            [(true, "GET / x\n".into()), (false, "OK".into())]
        );
        assert!(!more);

        let (parts, more) = follow(packets.iter().map(|(f, d)| (f, d.as_slice())), 5);
        assert_eq!(text(parts), [(true, "GET /".into())]);
        assert!(more);
    }

    #[test]
    fn data_after_a_gap_is_still_given_at_the_end() {
        let packets = [
            segment(true, 100, flag::ACK, b"ab"),
            segment(true, 110, flag::ACK, b"cd"),
        ];
        let (parts, _) = follow(packets.iter().map(|(f, d)| (f, d.as_slice())), 1000);
        assert_eq!(text(parts), [(true, "abcd".into())]);
    }

    #[test]
    fn sequence_numbers_wrap_around() {
        let packets = [
            segment(true, u32::MAX - 1, flag::ACK, b"abc"),
            segment(true, 1, flag::ACK, b"def"),
        ];
        let (parts, _) = follow(packets.iter().map(|(f, d)| (f, d.as_slice())), 1000);
        assert_eq!(text(parts), [(true, "abcdef".into())]);
        assert_eq!(notes(&packets.map(|p| (p, 0))), [None, None]);
    }
}
