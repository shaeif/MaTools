//! Neighbor Discovery: decoding the announcements switches and other
//! devices send to their link (LLDP, CDP, ...), and the table of neighbors
//! heard, merged across protocols and expired after their time to live.

use std::collections::BTreeMap;
use std::net::IpAddr;

pub mod cdp;
pub mod edp;
pub mod fdp;
pub mod lldp;
pub mod mndp;
pub mod sonmp;

/// The discovery protocols, in the order their details are preferred when a
/// neighbor announces with several.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Protocol {
    #[default]
    Lldp,
    Cdp,
    Edp,
    Fdp,
    Mndp,
    Sonmp,
}

/// What one announcement says about the device that sent it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Announcement {
    pub protocol: Protocol,
    /// The frame's source MAC address.
    pub source: [u8; 6],
    /// The device's own identity (e.g. LLDP's chassis ID), as text.
    pub chassis: Option<String>,
    pub name: Option<String>,
    /// The device's port this PC is connected to, short (`Gi1/0/12`).
    pub port: Option<String>,
    /// The same port, in full (`GigabitEthernet1/0/12`).
    pub port_description: Option<String>,
    pub management: Vec<IpAddr>,
    pub native_vlan: Option<u16>,
    pub voice_vlan: Option<u16>,
    /// Hardware, e.g. `cisco WS-C2960X-48FPD-L`.
    pub platform: Option<String>,
    /// Software, e.g. `IOS 15.2(7)E8`.
    pub software: Option<String>,
    /// e.g. `Switch`, `Router`, `IGMP`.
    pub capabilities: Vec<&'static str>,
    pub full_duplex: Option<bool>,
    pub speed_mbps: Option<u32>,
    /// Power over Ethernet, e.g. `15.4 W available`.
    pub poe: Option<String>,
    pub location: Option<String>,
    /// Seconds to keep it; 0: the device is leaving.
    pub ttl: u16,
}

/// Decodes a captured frame, if it is an announcement this module knows.
/// MNDP comes over UDP instead: see [`mndp::decode`].
pub fn decode(frame: &[u8]) -> Option<Announcement> {
    lldp::decode(frame)
        .or_else(|| cdp::decode(frame))
        .or_else(|| fdp::decode(frame))
        .or_else(|| edp::decode(frame))
        .or_else(|| sonmp::decode(frame))
}

/// A neighbor as shown: what its announcements say, merged.
#[derive(Debug, Clone, PartialEq)]
pub struct Neighbor {
    /// Stays the same while the neighbor is in the table.
    pub id: String,
    /// The protocols it was heard by, in [`Protocol`] order.
    pub protocols: Vec<Protocol>,
    /// Milliseconds since 1970.
    pub last_heard_ms: u64,
    pub expires_ms: u64,
    pub details: Announcement,
}

/// The neighbors heard on one link.
#[derive(Debug, Default)]
pub struct Table {
    entries: Vec<Entry>,
}

#[derive(Debug)]
struct Entry {
    id: String,
    heard: BTreeMap<Protocol, Heard>,
}

#[derive(Debug)]
struct Heard {
    announcement: Announcement,
    at_ms: u64,
    expires_ms: u64,
}

impl Entry {
    fn is(&self, other: &Announcement) -> bool {
        self.heard.values().any(|h| {
            let a = &h.announcement;
            a.source == other.source
                || (a.chassis.is_some() && a.chassis == other.chassis)
                || matches!(
                    (a.name.as_deref().map(identity), other.name.as_deref().map(identity)),
                    (Some(x), Some(y)) if !x.is_empty() && x == y
                )
        })
    }
}

impl Table {
    /// Records an announcement heard at `now_ms`. A time to live of 0 means
    /// the device is leaving: what it said by that protocol is dropped.
    pub fn hear(&mut self, announcement: Announcement, now_ms: u64) {
        let index = self.entries.iter().position(|e| e.is(&announcement));
        if announcement.ttl == 0 {
            if let Some(index) = index {
                self.entries[index].heard.remove(&announcement.protocol);
                if self.entries[index].heard.is_empty() {
                    self.entries.remove(index);
                }
            }
            return;
        }
        let heard = Heard {
            expires_ms: now_ms + u64::from(announcement.ttl) * 1000,
            at_ms: now_ms,
            announcement,
        };
        match index {
            Some(index) => {
                self.entries[index]
                    .heard
                    .insert(heard.announcement.protocol, heard);
            }
            None => self.entries.push(Entry {
                id: heard
                    .announcement
                    .source
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect(),
                heard: BTreeMap::from([(heard.announcement.protocol, heard)]),
            }),
        }
    }

    /// Drops what has outlived its time to live; whether anything went.
    pub fn expire(&mut self, now_ms: u64) -> bool {
        let mut changed = false;
        for entry in &mut self.entries {
            let before = entry.heard.len();
            entry.heard.retain(|_, h| h.expires_ms > now_ms);
            changed |= entry.heard.len() != before;
        }
        self.entries.retain(|e| !e.heard.is_empty());
        changed
    }

    /// Forgets what was heard by a protocol; whether anything went.
    pub fn forget(&mut self, protocol: Protocol) -> bool {
        let mut changed = false;
        for entry in &mut self.entries {
            changed |= entry.heard.remove(&protocol).is_some();
        }
        self.entries.retain(|e| !e.heard.is_empty());
        changed
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// The neighbors, in the order they were first heard.
    pub fn neighbors(&self) -> Vec<Neighbor> {
        self.entries.iter().map(merge).collect()
    }
}

fn merge(entry: &Entry) -> Neighbor {
    let all: Vec<&Announcement> = entry.heard.values().map(|h| &h.announcement).collect();
    let first = |pick: &dyn Fn(&Announcement) -> Option<String>| all.iter().find_map(|a| pick(a));
    let mut capabilities = Vec::new();
    for a in &all {
        for c in &a.capabilities {
            if !capabilities.contains(c) {
                capabilities.push(*c);
            }
        }
    }
    let mut management = Vec::new();
    for a in &all {
        for m in &a.management {
            if !management.contains(m) {
                management.push(*m);
            }
        }
    }
    let newest = entry.heard.values().max_by_key(|h| h.at_ms).expect("heard");
    Neighbor {
        id: entry.id.clone(),
        protocols: entry.heard.keys().copied().collect(),
        last_heard_ms: newest.at_ms,
        expires_ms: entry
            .heard
            .values()
            .map(|h| h.expires_ms)
            .max()
            .unwrap_or(0),
        details: Announcement {
            protocol: all[0].protocol,
            source: all[0].source,
            chassis: first(&|a| a.chassis.clone()),
            name: first(&|a| a.name.clone()),
            port: first(&|a| a.port.clone()),
            port_description: first(&|a| a.port_description.clone()),
            management,
            native_vlan: all.iter().find_map(|a| a.native_vlan),
            voice_vlan: all.iter().find_map(|a| a.voice_vlan),
            platform: first(&|a| a.platform.clone()),
            software: first(&|a| a.software.clone()),
            capabilities,
            full_duplex: all.iter().find_map(|a| a.full_duplex),
            speed_mbps: all.iter().find_map(|a| a.speed_mbps),
            poe: first(&|a| a.poe.clone()),
            location: first(&|a| a.location.clone()),
            ttl: all.iter().map(|a| a.ttl).max().unwrap_or(0),
        },
    }
}

/// A device name as the same device gives it by every protocol: CDP adds
/// the domain (`core-sw-01.lab.local`) or a serial (`sw(FOC123)`).
fn identity(name: &str) -> String {
    let name = name.split('(').next().unwrap_or(name);
    let name = name.split('.').next().unwrap_or(name);
    name.trim().to_ascii_lowercase()
}

/// `GigabitEthernet1/0/12` as switches show it short: `Gi1/0/12`.
pub fn short_port(port: &str) -> String {
    const NAMES: [(&str, &str); 10] = [
        ("HundredGigE", "Hu"),
        ("FortyGigabitEthernet", "Fo"),
        ("TwentyFiveGigE", "Twe"),
        ("TenGigabitEthernet", "Te"),
        ("TwoGigabitEthernet", "Tw"),
        ("FiveGigabitEthernet", "Fi"),
        ("GigabitEthernet", "Gi"),
        ("FastEthernet", "Fa"),
        ("Port-channel", "Po"),
        ("Ethernet", "Eth"),
    ];
    for (long, short) in NAMES {
        if let Some(rest) = port.strip_prefix(long)
            && rest.starts_with(|c: char| c.is_ascii_digit())
        {
            return format!("{short}{rest}");
        }
    }
    port.to_string()
}

/// A short software name from a long description: `Cisco IOS Software, …,
/// Version 15.2(7)E8, …` is `IOS 15.2(7)E8`; otherwise the first line.
pub fn short_software(text: &str) -> String {
    let first = text.lines().next().unwrap_or("").trim();
    if let Some(at) = first.find("Version ") {
        let version: String = first[at + 8..]
            .chars()
            .take_while(|c| !matches!(c, ',' | ' '))
            .collect();
        let family = ["IOS-XE", "IOS XE", "IOS-XR", "NX-OS", "IOS"]
            .into_iter()
            .find(|f| first.contains(f));
        if let Some(family) = family
            && !version.is_empty()
        {
            return format!("{family} {version}");
        }
    }
    first.to_string()
}

/// Destination, source, EtherType (or 802.3 length) and payload.
pub(crate) type Ethernet<'a> = ([u8; 6], [u8; 6], u16, &'a [u8]);

/// Reads a frame's destination, source, and the EtherType or 802.3 length
/// after any 802.1Q tags; returns them with the payload.
pub(crate) fn ethernet(frame: &[u8]) -> Option<Ethernet<'_>> {
    if frame.len() < 14 {
        return None;
    }
    let destination: [u8; 6] = frame[0..6].try_into().ok()?;
    let source: [u8; 6] = frame[6..12].try_into().ok()?;
    let mut at = 12;
    let mut kind = u16::from_be_bytes([frame[at], frame[at + 1]]);
    while kind == 0x8100 || kind == 0x88A8 {
        at += 4;
        if frame.len() < at + 2 {
            return None;
        }
        kind = u16::from_be_bytes([frame[at], frame[at + 1]]);
    }
    Some((destination, source, kind, &frame[at + 2..]))
}

/// Text as devices send it: trimmed, without trailing NULs.
pub(crate) fn text(bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    (!text.is_empty()).then(|| text.to_string())
}

pub(crate) fn mac_text(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(":")
}

#[cfg(test)]
pub(crate) fn fixture(hex: &str) -> Vec<u8> {
    let hex: String = hex.split_whitespace().collect();
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LLDP: &str = include_str!("fixtures/lldp-cisco-2960x.hex");
    const CDP: &str = include_str!("fixtures/cdp-cisco-2960x.hex");
    const PHONE: &str = include_str!("fixtures/cdp-ip-phone.hex");
    const MINIMAL: &str = include_str!("fixtures/lldp-minimal-tagged.hex");
    const SHUTDOWN: &str = include_str!("fixtures/lldp-shutdown.hex");

    fn heard(table: &mut Table, hex: &str, at_s: u64) {
        table.hear(decode(&fixture(hex)).unwrap(), at_s * 1000);
    }

    #[test]
    fn a_switch_heard_by_lldp_and_cdp_is_one_neighbor() {
        let mut table = Table::default();
        heard(&mut table, LLDP, 0);
        heard(&mut table, CDP, 5);

        let neighbors = table.neighbors();

        assert_eq!(neighbors.len(), 1);
        let n = &neighbors[0];
        assert_eq!(n.protocols, [Protocol::Lldp, Protocol::Cdp]);
        assert_eq!(n.details.name.as_deref(), Some("core-sw-01"));
        assert_eq!(n.details.port.as_deref(), Some("Gi1/0/12"));
        assert_eq!(
            n.details.port_description.as_deref(),
            Some("GigabitEthernet1/0/12")
        );
        assert_eq!(
            n.details.platform.as_deref(),
            Some("WS-C2960X-48FPD-L"),
            "LLDP first"
        );
        assert_eq!(n.details.capabilities, ["Switch", "IGMP"]);
        assert_eq!(n.last_heard_ms, 5000);
        assert_eq!(n.expires_ms, 185_000, "CDP's 180 s from 5 s");
    }

    #[test]
    fn devices_with_the_same_name_but_another_mac_are_merged() {
        let mut table = Table::default();
        heard(&mut table, LLDP, 0);
        let mut cdp = decode(&fixture(CDP)).unwrap();
        cdp.source = [2, 0, 0, 0, 0, 1];
        table.hear(cdp, 1000);

        assert_eq!(table.neighbors().len(), 1);
    }

    #[test]
    fn different_devices_are_separate_rows_in_the_order_heard() {
        let mut table = Table::default();
        heard(&mut table, LLDP, 0);
        heard(&mut table, PHONE, 1);
        heard(&mut table, MINIMAL, 2);

        let names: Vec<_> = table
            .neighbors()
            .iter()
            .map(|n| n.details.name.clone())
            .collect();
        assert_eq!(
            names,
            [
                Some("core-sw-01".into()),
                Some("SEP001122334455".into()),
                None
            ]
        );
    }

    #[test]
    fn neighbors_expire_after_their_time_to_live() {
        let mut table = Table::default();
        heard(&mut table, LLDP, 0);
        heard(&mut table, CDP, 0);

        assert!(!table.expire(119_000));
        assert!(table.expire(121_000), "LLDP's 120 s are over");
        assert_eq!(table.neighbors()[0].protocols, [Protocol::Cdp]);
        assert!(table.expire(181_000));
        assert!(table.neighbors().is_empty());
    }

    #[test]
    fn hearing_again_extends_the_time() {
        let mut table = Table::default();
        heard(&mut table, LLDP, 0);
        heard(&mut table, LLDP, 100);

        assert!(!table.expire(200_000));
        assert_eq!(table.neighbors()[0].expires_ms, 220_000);
    }

    #[test]
    fn a_device_that_says_it_is_leaving_goes_at_once() {
        let mut table = Table::default();
        heard(&mut table, MINIMAL, 0);
        heard(&mut table, SHUTDOWN, 1);

        assert!(table.neighbors().is_empty());
    }

    #[test]
    fn forgetting_a_protocol_keeps_what_others_said() {
        let mut table = Table::default();
        heard(&mut table, LLDP, 0);
        heard(&mut table, CDP, 0);

        assert!(table.forget(Protocol::Cdp));

        assert_eq!(table.neighbors()[0].protocols, [Protocol::Lldp]);
    }

    #[test]
    fn port_names_are_shortened_like_switches_do() {
        assert_eq!(short_port("GigabitEthernet1/0/12"), "Gi1/0/12");
        assert_eq!(short_port("TenGigabitEthernet1/1/1"), "Te1/1/1");
        assert_eq!(short_port("FastEthernet0/3"), "Fa0/3");
        assert_eq!(short_port("Port 1"), "Port 1");
        assert_eq!(short_port("ether3"), "ether3");
    }

    #[test]
    fn software_descriptions_are_shortened() {
        assert_eq!(
            short_software(
                "Cisco IOS Software, C2960X Software (C2960X-UNIVERSALK9-M), Version 15.2(7)E8, RELEASE SOFTWARE (fc1)\nTechnical Support"
            ),
            "IOS 15.2(7)E8"
        );
        assert_eq!(short_software("RouterOS 7.14.3"), "RouterOS 7.14.3");
    }
}
