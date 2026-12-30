//! What a capture is made of: its protocols, conversations and endpoints,
//! and its traffic over time.

use std::collections::{BTreeMap, HashMap};

use super::filter::Subject;
use super::streams::{Note, Stream};

#[derive(Debug, Default)]
pub struct Statistics {
    pub packets: u64,
    pub bytes: u64,
    /// When the first and last packet passed.
    first_us: Option<u64>,
    last_us: u64,
    protocols: BTreeMap<Vec<&'static str>, (u64, u64)>,
    conversations: HashMap<Key, Conversation>,
    endpoints: HashMap<String, Endpoint>,
    seconds: BTreeMap<u64, (u64, u64)>,
    notes: HashMap<Note, u64>,
}

/// A TCP or UDP conversation, or the rest of what two addresses say.
#[derive(Debug, PartialEq, Eq, Hash)]
enum Key {
    Stream(Stream),
    Addresses(String, String),
}

/// A protocol within those around it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolShare {
    pub name: &'static str,
    /// How many protocols are around it.
    pub depth: usize,
    pub packets: u64,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversation {
    /// The side whose packet came first, with its port if any.
    pub a: String,
    pub b: String,
    pub protocol: String,
    pub stream: Option<Stream>,
    pub packets_a_to_b: u64,
    pub bytes_a_to_b: u64,
    pub packets_b_to_a: u64,
    pub bytes_b_to_a: u64,
    pub first_us: u64,
    pub last_us: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Endpoint {
    pub address: String,
    pub packets_sent: u64,
    pub bytes_sent: u64,
    pub packets_received: u64,
    pub bytes_received: u64,
}

/// A second of the capture, counted from its first packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Second {
    pub at: u64,
    pub packets: u64,
    pub bytes: u64,
}

impl Statistics {
    pub fn add(&mut self, packet: &Subject, time_us: u64) {
        let bytes = u64::from(packet.length);
        self.packets += 1;
        self.bytes += bytes;
        let first = *self.first_us.get_or_insert(time_us);
        self.last_us = self.last_us.max(time_us);
        let second = self
            .seconds
            .entry(time_us.saturating_sub(first) / 1_000_000)
            .or_default();
        second.0 += 1;
        second.1 += bytes;
        if let Some(note) = packet.note {
            *self.notes.entry(note).or_default() += 1;
        }

        let protocols = &packet.facts.protocols;
        for depth in 1..=protocols.len() {
            // The key is made only the first time.
            let share = match self.protocols.get_mut(&protocols[..depth]) {
                Some(share) => share,
                None => self
                    .protocols
                    .entry(protocols[..depth].to_vec())
                    .or_default(),
            };
            share.0 += 1;
            share.1 += bytes;
        }

        for (address, sent) in [(packet.source, true), (packet.destination, false)] {
            if address.is_empty() {
                continue;
            }
            let endpoint = self
                .endpoints
                .entry(address.to_string())
                .or_insert_with(|| Endpoint {
                    address: address.to_string(),
                    ..Endpoint::default()
                });
            if sent {
                endpoint.packets_sent += 1;
                endpoint.bytes_sent += bytes;
            } else {
                endpoint.packets_received += 1;
                endpoint.bytes_received += bytes;
            }
        }
        if packet.source.is_empty() {
            return;
        }

        let named = |address: &str, port: u16| {
            if address.contains(':') {
                format!("[{address}]:{port}")
            } else {
                format!("{address}:{port}")
            }
        };
        let ports = packet.facts.ports.as_ref();
        let (from, to) = match ports {
            Some(ports) => (
                named(packet.source, ports.source),
                named(packet.destination, ports.destination),
            ),
            None => (packet.source.into(), packet.destination.into()),
        };
        let key = match packet.stream {
            Some(stream) => Key::Stream(stream),
            None => Key::Addresses(from.clone().min(to.clone()), from.clone().max(to.clone())),
        };
        let conversation = self
            .conversations
            .entry(key)
            .or_insert_with(|| Conversation {
                a: from.clone(),
                b: to,
                protocol: String::new(),
                stream: packet.stream,
                packets_a_to_b: 0,
                bytes_a_to_b: 0,
                packets_b_to_a: 0,
                bytes_b_to_a: 0,
                first_us: time_us,
                last_us: time_us,
            });
        // Named after what is in it, once a packet shows that.
        if conversation.protocol.is_empty() || matches!(&*conversation.protocol, "TCP" | "UDP") {
            conversation.protocol = packet.protocol.to_string();
        }
        conversation.last_us = conversation.last_us.max(time_us);
        if conversation.a == from {
            conversation.packets_a_to_b += 1;
            conversation.bytes_a_to_b += bytes;
        } else {
            conversation.packets_b_to_a += 1;
            conversation.bytes_b_to_a += bytes;
        }
    }

    /// From the first packet to the last, in microseconds.
    pub fn duration_us(&self) -> u64 {
        self.last_us.saturating_sub(self.first_us.unwrap_or(0))
    }

    /// Each protocol after the one around it.
    pub fn protocols(&self) -> Vec<ProtocolShare> {
        self.protocols
            .iter()
            .map(|(path, (packets, bytes))| ProtocolShare {
                name: path.last().copied().unwrap_or_default(),
                depth: path.len() - 1,
                packets: *packets,
                bytes: *bytes,
            })
            .collect()
    }

    /// The conversations with the most bytes, at most `most`.
    pub fn conversations(&self, most: usize) -> Vec<Conversation> {
        let mut all: Vec<_> = self.conversations.values().cloned().collect();
        all.sort_by_key(|c| {
            (
                std::cmp::Reverse(c.bytes_a_to_b + c.bytes_b_to_a),
                c.first_us,
            )
        });
        all.truncate(most);
        all
    }

    /// The addresses with the most bytes, at most `most`.
    pub fn endpoints(&self, most: usize) -> Vec<Endpoint> {
        let mut all: Vec<_> = self.endpoints.values().cloned().collect();
        all.sort_by(|x, y| {
            (y.bytes_sent + y.bytes_received)
                .cmp(&(x.bytes_sent + x.bytes_received))
                .then_with(|| x.address.cmp(&y.address))
        });
        all.truncate(most);
        all
    }

    /// The traffic over time, in at most `most` equal steps of whole
    /// seconds; how many seconds each is.
    pub fn over_time(&self, most: u64) -> (u64, Vec<Second>) {
        let Some((&last, _)) = self.seconds.last_key_value() else {
            return (1, Vec::new());
        };
        let step = (last + 1).div_ceil(most);
        let mut steps: Vec<Second> = (0..=last / step)
            .map(|at| Second {
                at: at * step,
                packets: 0,
                bytes: 0,
            })
            .collect();
        for (second, (packets, bytes)) in &self.seconds {
            let step = &mut steps[(second / step) as usize];
            step.packets += packets;
            step.bytes += bytes;
        }
        (step, steps)
    }

    pub fn noted(&self, note: Note) -> u64 {
        self.notes.get(&note).copied().unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::super::decode::Facts;
    use super::*;

    fn add(statistics: &mut Statistics, from: &str, to: &str, deep: &'static str, at: u64) {
        let facts = Facts {
            protocols: vec!["Ethernet", "IPv4", deep],
            ..Facts::default()
        };
        statistics.add(
            &Subject {
                number: 1,
                length: 100,
                source: from,
                destination: to,
                protocol: deep,
                info: "",
                facts: &facts,
                stream: None,
                note: (deep == "TCP").then_some(Note::Reset),
                data: &[],
            },
            at * 1_000_000,
        );
    }

    #[test]
    fn counts_protocols_conversations_endpoints_and_time() {
        let mut statistics = Statistics::default();
        add(&mut statistics, "b", "a", "ICMP", 50);
        add(&mut statistics, "a", "b", "ICMP", 50);
        add(&mut statistics, "a", "c", "TCP", 59);

        let shares: Vec<_> = statistics
            .protocols()
            .iter()
            .map(|p| (p.depth, p.name, p.packets))
            .collect();
        assert_eq!(
            shares,
            [
                (0, "Ethernet", 3),
                (1, "IPv4", 3),
                (2, "ICMP", 2),
                (2, "TCP", 1)
            ]
        );
        let conversations = statistics.conversations(10);
        assert_eq!(conversations.len(), 2);
        assert_eq!((&*conversations[0].a, &*conversations[0].b), ("b", "a"));
        assert_eq!(conversations[0].bytes_a_to_b, 100);
        assert_eq!(conversations[0].bytes_b_to_a, 100);
        assert_eq!(statistics.conversations(1).len(), 1);
        let endpoints = statistics.endpoints(10);
        assert_eq!(endpoints[0].address, "a");
        assert_eq!(
            (endpoints[0].bytes_sent, endpoints[0].bytes_received),
            (200, 100)
        );
        assert_eq!(statistics.duration_us(), 9_000_000);
        assert_eq!(statistics.noted(Note::Reset), 1);

        let (step, over_time) = statistics.over_time(100);
        assert_eq!((step, over_time.len()), (1, 10));
        assert_eq!((over_time[0].packets, over_time[5].packets), (2, 0));
        let (step, over_time) = statistics.over_time(4);
        assert_eq!((step, over_time.len()), (3, 4));
        assert_eq!(over_time[3].packets, 1);
    }
}
