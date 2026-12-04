//! The DHCP server's decisions: which address a client is offered, when a
//! request is acknowledged or refused, and the options sent. No sockets or
//! clocks: the caller passes each message in with the time, and sends the
//! reply it gets back.

use std::net::{Ipv4Addr, SocketAddrV4};

use super::packet::{
    BOOT_REPLY, BROADCAST_FLAG, CLIENT_PORT, MessageType, Packet, SERVER_PORT, option,
};
use crate::subnet::{Subnet, mask_from_prefix};

/// How long an offered address is held for the client that was offered it.
pub const OFFER_HOLD_SECONDS: u64 = 60;

/// What the server hands out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// This PC's address on the interface served; sent as the server id.
    pub server: Ipv4Addr,
    pub prefix: u8,
    pub pool_start: Ipv4Addr,
    pub pool_end: Ipv4Addr,
    pub lease_seconds: u32,
    pub router: Option<Ipv4Addr>,
    pub dns: Vec<Ipv4Addr>,
    pub domain: Option<String>,
    pub wins: Option<Ipv4Addr>,
    /// Further options by code, already encoded, sent after the others.
    pub extra_options: Vec<(u8, Vec<u8>)>,
    /// Refuse (NAK) requests for addresses this server can't give, or from
    /// clients it has no lease for, instead of staying silent.
    pub authoritative: bool,
    /// Addresses pinned to devices. A reserved address may be outside the
    /// pool (but in the subnet) and is never given to anyone else.
    pub reservations: Vec<Reservation>,
    /// Answer only devices with a reservation.
    pub reserved_only: bool,
}

/// An address pinned to a device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reservation {
    /// `AA-BB-CC-DD-EE-FF`
    pub mac: String,
    pub address: Ipv4Addr,
}

/// An address given to (or offered to) a client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lease {
    /// `AA-BB-CC-DD-EE-FF`
    pub mac: String,
    pub address: Ipv4Addr,
    pub hostname: Option<String>,
    /// Seconds since 1970 when it runs out.
    pub expires: u64,
    /// Acknowledged, not just offered.
    pub bound: bool,
}

/// A reply to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub packet: Packet,
    pub to: SocketAddrV4,
}

/// What handling one message did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Handled {
    pub reply: Option<Reply>,
    /// A lease was granted, renewed, released or declined: worth saving.
    pub leases_changed: bool,
}

/// The server's state: its settings and every lease.
#[derive(Debug, Clone)]
pub struct Server {
    config: Config,
    leases: Vec<Lease>,
    /// Addresses a client said are in use by someone else, until when.
    declined: Vec<(Ipv4Addr, u64)>,
}

impl Server {
    pub fn new(config: Config, leases: Vec<Lease>) -> Server {
        Server {
            config,
            leases,
            declined: Vec::new(),
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn leases(&self) -> &[Lease] {
        &self.leases
    }

    /// Acknowledged leases that haven't run out.
    pub fn active_leases(&self, now: u64) -> impl Iterator<Item = &Lease> {
        self.leases
            .iter()
            .filter(move |lease| lease.bound && lease.expires > now)
    }

    /// Answers one message from a client, received at `now` (seconds since
    /// 1970).
    pub fn handle(&mut self, request: &Packet, now: u64) -> Handled {
        if request.op != super::packet::BOOT_REQUEST {
            return Handled::default();
        }
        match request.message_type() {
            Some(MessageType::Discover) => self.discover(request, now),
            Some(MessageType::Request) => self.request(request, now),
            Some(MessageType::Release) => self.release(request, now),
            Some(MessageType::Decline) => self.decline(request, now),
            Some(MessageType::Inform) => self.inform(request),
            _ => Handled::default(),
        }
    }

    fn reservation(&self, mac: &str) -> Option<Ipv4Addr> {
        self.config
            .reservations
            .iter()
            .find(|r| r.mac.eq_ignore_ascii_case(mac))
            .map(|r| r.address)
    }

    /// Reserved-only mode ignores devices without a reservation.
    fn ignores(&self, mac: &str) -> bool {
        self.config.reserved_only && self.reservation(mac).is_none()
    }

    fn discover(&mut self, request: &Packet, now: u64) -> Handled {
        let mac = request.mac();
        if self.ignores(&mac) {
            return Handled::default();
        }
        let Some(address) = self.address_for(&mac, request, now) else {
            return Handled::default();
        };
        let hostname = request.hostname();
        match self.leases.iter_mut().find(|l| l.mac == mac) {
            // A client renewing early through DISCOVER keeps its lease.
            Some(lease) if lease.address == address && lease.bound && lease.expires > now => {
                if hostname.is_some() {
                    lease.hostname = hostname;
                }
            }
            Some(lease) => {
                *lease = Lease {
                    mac: mac.clone(),
                    address,
                    hostname: hostname.or(lease.hostname.take()),
                    expires: now + OFFER_HOLD_SECONDS,
                    bound: false,
                }
            }
            None => self.leases.push(Lease {
                mac: mac.clone(),
                address,
                hostname,
                expires: now + OFFER_HOLD_SECONDS,
                bound: false,
            }),
        }
        Handled {
            reply: Some(self.reply(request, MessageType::Offer, address)),
            leases_changed: false,
        }
    }

    fn request(&mut self, request: &Packet, now: u64) -> Handled {
        let mac = request.mac();
        if self.ignores(&mac) {
            return Handled::default();
        }
        let server_id = request.address_option(option::SERVER_ID);
        if server_id.is_some_and(|id| id != self.config.server) {
            // The client chose another server's offer: forget ours.
            self.leases.retain(|l| l.mac != mac || l.bound);
            return Handled::default();
        }
        let wanted = request
            .address_option(option::REQUESTED_ADDRESS)
            .or((!request.ciaddr.is_unspecified()).then_some(request.ciaddr));
        let Some(wanted) = wanted else {
            return Handled::default();
        };
        // Choosing our offer, or confirming an address we gave it before.
        let known = server_id.is_some()
            || self
                .leases
                .iter()
                .any(|l| l.mac == mac && l.address == wanted);
        if known && self.can_give(&mac, wanted, now) {
            let hostname = request.hostname();
            let lease = Lease {
                mac: mac.clone(),
                address: wanted,
                hostname: hostname
                    .or_else(|| self.leases.iter().find(|l| l.mac == mac)?.hostname.clone()),
                expires: now + u64::from(self.config.lease_seconds),
                bound: true,
            };
            self.leases.retain(|l| l.mac != mac);
            self.leases.push(lease);
            let mut reply = self.reply(request, MessageType::Ack, wanted);
            reply.packet.ciaddr = request.ciaddr;
            return Handled {
                reply: Some(reply),
                leases_changed: true,
            };
        }
        if server_id.is_some() || self.config.authoritative {
            return Handled {
                reply: Some(self.nak(request)),
                leases_changed: false,
            };
        }
        Handled::default()
    }

    fn release(&mut self, request: &Packet, now: u64) -> Handled {
        let mac = request.mac();
        let Some(lease) = self
            .leases
            .iter_mut()
            .find(|l| l.mac == mac && l.address == request.ciaddr && l.bound)
        else {
            return Handled::default();
        };
        // Kept (run out) so the client gets the same address next time.
        lease.expires = now;
        lease.bound = false;
        Handled {
            reply: None,
            leases_changed: true,
        }
    }

    fn decline(&mut self, request: &Packet, now: u64) -> Handled {
        let mac = request.mac();
        let Some(address) = request.address_option(option::REQUESTED_ADDRESS) else {
            return Handled::default();
        };
        self.leases
            .retain(|l| !(l.mac == mac && l.address == address));
        self.declined
            .retain(|(a, until)| *a != address && *until > now);
        self.declined
            .push((address, now + u64::from(self.config.lease_seconds)));
        Handled {
            reply: None,
            leases_changed: true,
        }
    }

    fn inform(&self, request: &Packet) -> Handled {
        if request.ciaddr.is_unspecified() {
            return Handled::default();
        }
        let mut reply = self.reply(request, MessageType::Ack, Ipv4Addr::UNSPECIFIED);
        reply.packet.ciaddr = request.ciaddr;
        // An INFORM gets the settings, not a lease.
        reply.packet.options.retain(|(code, _)| {
            !matches!(
                *code,
                option::LEASE_TIME | option::RENEWAL_TIME | option::REBINDING_TIME
            )
        });
        if request.giaddr.is_unspecified() {
            reply.to = SocketAddrV4::new(request.ciaddr, CLIENT_PORT);
        }
        Handled {
            reply: Some(reply),
            leases_changed: false,
        }
    }

    /// The address to offer `mac`: its own lease's, else the one it asks
    /// for, else a free one (never used first, then the longest run out).
    fn address_for(&self, mac: &str, request: &Packet, now: u64) -> Option<Ipv4Addr> {
        if let Some(reserved) = self.reservation(mac) {
            return self.can_give(mac, reserved, now).then_some(reserved);
        }
        if let Some(lease) = self.leases.iter().find(|l| l.mac == mac)
            && self.can_give(mac, lease.address, now)
        {
            return Some(lease.address);
        }
        if let Some(wanted) = request.address_option(option::REQUESTED_ADDRESS)
            && self.can_give(mac, wanted, now)
        {
            return Some(wanted);
        }
        let start = u32::from(self.config.pool_start);
        let end = u32::from(self.config.pool_end);
        let never_used = (start..=end)
            .map(Ipv4Addr::from)
            .find(|&a| self.can_give(mac, a, now) && !self.leases.iter().any(|l| l.address == a));
        never_used.or_else(|| {
            let mut expired: Vec<&Lease> = self
                .leases
                .iter()
                .filter(|l| self.can_give(mac, l.address, now))
                .collect();
            expired.sort_by_key(|l| l.expires);
            expired.first().map(|l| l.address)
        })
    }

    /// Whether `address` may go to `mac` now: its reservation, or in the
    /// pool and reserved for no one; not this PC's, not declined, and not
    /// held by another client.
    fn can_give(&self, mac: &str, address: Ipv4Addr, now: u64) -> bool {
        let value = u32::from(address);
        let allowed = match self.reservation(mac) {
            Some(reserved) => reserved == address,
            None => {
                (u32::from(self.config.pool_start)..=u32::from(self.config.pool_end))
                    .contains(&value)
                    && !self
                        .config
                        .reservations
                        .iter()
                        .any(|r| r.address == address)
            }
        };
        allowed
            && self.subnet().contains(address)
            && address != self.config.server
            && !self
                .declined
                .iter()
                .any(|(a, until)| *a == address && *until > now)
            && !self
                .leases
                .iter()
                .any(|l| l.address == address && l.mac != mac && l.expires > now)
    }

    fn subnet(&self) -> Subnet {
        Subnet {
            address: self.config.server,
            prefix: self.config.prefix,
        }
    }

    /// An OFFER or ACK of `address` with every configured option.
    fn reply(&self, request: &Packet, kind: MessageType, address: Ipv4Addr) -> Reply {
        let config = &self.config;
        let lease = config.lease_seconds;
        let mut options: Vec<(u8, Vec<u8>)> = vec![
            (option::MESSAGE_TYPE, vec![kind as u8]),
            (option::SERVER_ID, config.server.octets().to_vec()),
            (option::LEASE_TIME, lease.to_be_bytes().to_vec()),
            (option::RENEWAL_TIME, (lease / 2).to_be_bytes().to_vec()),
            (
                option::REBINDING_TIME,
                (lease / 8 * 7).to_be_bytes().to_vec(),
            ),
            (
                option::SUBNET_MASK,
                mask_from_prefix(config.prefix).octets().to_vec(),
            ),
        ];
        if let Some(router) = config.router {
            options.push((option::ROUTER, router.octets().to_vec()));
        }
        if !config.dns.is_empty() {
            options.push((option::DNS_SERVERS, addresses(&config.dns)));
        }
        if let Some(domain) = &config.domain {
            options.push((option::DOMAIN_NAME, domain.as_bytes().to_vec()));
        }
        if let Some(wins) = config.wins {
            options.push((option::WINS_SERVERS, wins.octets().to_vec()));
        }
        for (code, value) in &config.extra_options {
            if !options.iter().any(|(c, _)| c == code) {
                options.push((*code, value.clone()));
            }
        }
        Reply {
            packet: Packet {
                op: BOOT_REPLY,
                htype: request.htype,
                hlen: request.hlen,
                hops: 0,
                xid: request.xid,
                secs: 0,
                flags: request.flags,
                ciaddr: Ipv4Addr::UNSPECIFIED,
                yiaddr: address,
                siaddr: Ipv4Addr::UNSPECIFIED,
                giaddr: request.giaddr,
                chaddr: request.chaddr,
                sname: [0; 64],
                file: [0; 128],
                options,
            },
            to: destination(request),
        }
    }

    fn nak(&self, request: &Packet) -> Reply {
        let mut reply = self.reply(request, MessageType::Nak, Ipv4Addr::UNSPECIFIED);
        reply.packet.options = vec![
            (option::MESSAGE_TYPE, vec![MessageType::Nak as u8]),
            (option::SERVER_ID, self.config.server.octets().to_vec()),
        ];
        if !request.giaddr.is_unspecified() {
            reply.packet.flags |= BROADCAST_FLAG;
        }
        reply
    }
}

/// Where a reply goes: to the relay agent if there is one, else broadcast
/// on the interface (a client without an address can't be reached
/// otherwise without writing to the ARP cache).
fn destination(request: &Packet) -> SocketAddrV4 {
    if !request.giaddr.is_unspecified() {
        SocketAddrV4::new(request.giaddr, SERVER_PORT)
    } else if !request.ciaddr.is_unspecified() {
        SocketAddrV4::new(request.ciaddr, CLIENT_PORT)
    } else {
        SocketAddrV4::new(Ipv4Addr::BROADCAST, CLIENT_PORT)
    }
}

fn addresses(list: &[Ipv4Addr]) -> Vec<u8> {
    list.iter().flat_map(|a| a.octets()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dhcp::packet::tests::discover;

    const SERVER: Ipv4Addr = Ipv4Addr::new(192, 168, 50, 1);
    const PC: [u8; 6] = [0x3C, 0x7C, 0x3F, 0x11, 0x22, 0x33];
    const PHONE: [u8; 6] = [0xA4, 0x50, 0x46, 0x9E, 0x01, 0x7C];
    const NOW: u64 = 1_767_225_600;

    fn config() -> Config {
        Config {
            server: SERVER,
            prefix: 24,
            pool_start: Ipv4Addr::new(192, 168, 50, 100),
            pool_end: Ipv4Addr::new(192, 168, 50, 102),
            lease_seconds: 8 * 3600,
            router: Some(SERVER),
            dns: vec![Ipv4Addr::new(1, 1, 1, 1), Ipv4Addr::new(8, 8, 8, 8)],
            domain: Some("lab.local".into()),
            wins: None,
            extra_options: vec![],
            authoritative: true,
            reservations: vec![],
            reserved_only: false,
        }
    }

    fn server() -> Server {
        Server::new(config(), vec![])
    }

    fn request(mac: [u8; 6], address: Ipv4Addr, server_id: Option<Ipv4Addr>) -> Packet {
        let mut packet = discover(mac, 7);
        packet.options[0] = (option::MESSAGE_TYPE, vec![MessageType::Request as u8]);
        packet
            .options
            .push((option::REQUESTED_ADDRESS, address.octets().to_vec()));
        if let Some(id) = server_id {
            packet
                .options
                .push((option::SERVER_ID, id.octets().to_vec()));
        }
        packet
    }

    fn reply_of(handled: &Handled) -> &Packet {
        &handled.reply.as_ref().expect("a reply").packet
    }

    #[test]
    fn offers_the_first_free_address_with_every_option() {
        let mut server = server();

        let handled = server.handle(&discover(PC, 7), NOW);

        let offer = reply_of(&handled);
        assert_eq!(offer.message_type(), Some(MessageType::Offer));
        assert_eq!(offer.yiaddr, Ipv4Addr::new(192, 168, 50, 100));
        assert_eq!(offer.xid, 7);
        assert_eq!(offer.op, BOOT_REPLY);
        assert_eq!(offer.address_option(option::SERVER_ID), Some(SERVER));
        assert_eq!(
            offer.option(option::LEASE_TIME),
            Some(&28_800u32.to_be_bytes()[..])
        );
        assert_eq!(
            offer.option(option::RENEWAL_TIME),
            Some(&14_400u32.to_be_bytes()[..])
        );
        assert_eq!(
            offer.option(option::REBINDING_TIME),
            Some(&25_200u32.to_be_bytes()[..])
        );
        assert_eq!(
            offer.option(option::SUBNET_MASK),
            Some(&[255, 255, 255, 0][..])
        );
        assert_eq!(offer.option(option::ROUTER), Some(&[192, 168, 50, 1][..]));
        assert_eq!(
            offer.option(option::DNS_SERVERS),
            Some(&[1, 1, 1, 1, 8, 8, 8, 8][..])
        );
        assert_eq!(offer.option(option::DOMAIN_NAME), Some(&b"lab.local"[..]));
        assert_eq!(offer.option(option::WINS_SERVERS), None);
        assert_eq!(
            handled.reply.unwrap().to,
            SocketAddrV4::new(Ipv4Addr::BROADCAST, 68)
        );
        assert!(!handled.leases_changed);
    }

    #[test]
    fn acknowledges_the_offered_address_and_grants_a_lease() {
        let mut server = server();
        server.handle(&discover(PC, 7), NOW);

        let handled = server.handle(
            &request(PC, Ipv4Addr::new(192, 168, 50, 100), Some(SERVER)),
            NOW + 1,
        );

        let ack = reply_of(&handled);
        assert_eq!(ack.message_type(), Some(MessageType::Ack));
        assert_eq!(ack.yiaddr, Ipv4Addr::new(192, 168, 50, 100));
        assert_eq!(ack.option(option::DOMAIN_NAME), Some(&b"lab.local"[..]));
        assert!(handled.leases_changed);
        assert_eq!(
            server.active_leases(NOW + 1).collect::<Vec<_>>(),
            [&Lease {
                mac: "3C-7C-3F-11-22-33".into(),
                address: Ipv4Addr::new(192, 168, 50, 100),
                hostname: Some("DESKTOP-7QK2".into()),
                expires: NOW + 1 + 28_800,
                bound: true,
            }]
        );
    }

    #[test]
    fn a_second_client_gets_the_next_address() {
        let mut server = server();
        server.handle(&discover(PC, 7), NOW);

        let offer = server.handle(&discover(PHONE, 8), NOW);

        assert_eq!(reply_of(&offer).yiaddr, Ipv4Addr::new(192, 168, 50, 101));
    }

    #[test]
    fn a_client_gets_its_own_address_back() {
        let mut server = server();
        server.handle(&discover(PC, 7), NOW);
        server.handle(
            &request(PC, Ipv4Addr::new(192, 168, 50, 100), Some(SERVER)),
            NOW,
        );
        server.handle(&discover(PHONE, 8), NOW);

        let later = server.handle(&discover(PC, 9), NOW + 100_000);

        assert_eq!(reply_of(&later).yiaddr, Ipv4Addr::new(192, 168, 50, 100));
    }

    #[test]
    fn offers_the_address_a_client_asks_for_if_free() {
        let mut server = server();
        let mut asking = discover(PC, 7);
        asking
            .options
            .push((option::REQUESTED_ADDRESS, vec![192, 168, 50, 102]));

        let offer = server.handle(&asking, NOW);

        assert_eq!(reply_of(&offer).yiaddr, Ipv4Addr::new(192, 168, 50, 102));
    }

    #[test]
    fn never_offers_this_pcs_own_address() {
        let mut server = Server::new(
            Config {
                pool_start: SERVER,
                pool_end: Ipv4Addr::new(192, 168, 50, 2),
                ..config()
            },
            vec![],
        );

        let offer = server.handle(&discover(PC, 7), NOW);

        assert_eq!(reply_of(&offer).yiaddr, Ipv4Addr::new(192, 168, 50, 2));
    }

    #[test]
    fn stays_silent_when_the_pool_is_full() {
        let mut server = server();
        for (n, mac) in [[1; 6], [2; 6], [3; 6]].into_iter().enumerate() {
            server.handle(&discover(mac, n as u32), NOW);
        }

        assert_eq!(server.handle(&discover(PC, 7), NOW), Handled::default());
    }

    #[test]
    fn an_offer_not_taken_up_frees_its_address() {
        let mut server = server();
        server.handle(&discover(PC, 7), NOW);

        let offer = server.handle(&discover(PHONE, 8), NOW + OFFER_HOLD_SECONDS + 1);

        assert_eq!(
            reply_of(&offer).yiaddr,
            Ipv4Addr::new(192, 168, 50, 101),
            "never used first"
        );
    }

    #[test]
    fn forgets_its_offer_when_the_client_picks_another_server() {
        let mut server = server();
        server.handle(&discover(PC, 7), NOW);

        let handled = server.handle(
            &request(
                PC,
                Ipv4Addr::new(10, 0, 0, 5),
                Some(Ipv4Addr::new(10, 0, 0, 1)),
            ),
            NOW,
        );

        assert_eq!(handled, Handled::default());
        assert!(server.leases().is_empty());
    }

    #[test]
    fn refuses_an_address_held_by_another_client() {
        let mut server = server();
        server.handle(&discover(PC, 7), NOW);
        server.handle(
            &request(PC, Ipv4Addr::new(192, 168, 50, 100), Some(SERVER)),
            NOW,
        );

        let handled = server.handle(&request(PHONE, Ipv4Addr::new(192, 168, 50, 100), None), NOW);

        let nak = reply_of(&handled);
        assert_eq!(nak.message_type(), Some(MessageType::Nak));
        assert_eq!(nak.yiaddr, Ipv4Addr::UNSPECIFIED);
        assert_eq!(nak.options.len(), 2);
    }

    #[test]
    fn refuses_an_address_from_another_network_when_authoritative() {
        let mut server = server();
        let wrong = request(PC, Ipv4Addr::new(10, 1, 1, 50), None);

        assert_eq!(
            reply_of(&server.handle(&wrong, NOW)).message_type(),
            Some(MessageType::Nak)
        );

        let mut quiet = Server::new(
            Config {
                authoritative: false,
                ..config()
            },
            vec![],
        );
        assert_eq!(quiet.handle(&wrong, NOW), Handled::default());
    }

    #[test]
    fn renews_a_lease_sent_to_the_clients_address() {
        let mut server = server();
        server.handle(&discover(PC, 7), NOW);
        server.handle(
            &request(PC, Ipv4Addr::new(192, 168, 50, 100), Some(SERVER)),
            NOW,
        );
        let mut renewal = discover(PC, 9);
        renewal.options[0] = (option::MESSAGE_TYPE, vec![MessageType::Request as u8]);
        renewal.ciaddr = Ipv4Addr::new(192, 168, 50, 100);
        renewal.flags = 0;

        let handled = server.handle(&renewal, NOW + 14_400);

        let reply = handled.reply.unwrap();
        assert_eq!(reply.packet.message_type(), Some(MessageType::Ack));
        assert_eq!(reply.packet.ciaddr, Ipv4Addr::new(192, 168, 50, 100));
        assert_eq!(
            reply.to,
            SocketAddrV4::new(Ipv4Addr::new(192, 168, 50, 100), 68)
        );
        assert_eq!(server.leases()[0].expires, NOW + 14_400 + 28_800);
    }

    #[test]
    fn a_release_ends_the_lease_but_remembers_the_client() {
        let mut server = server();
        server.handle(&discover(PC, 7), NOW);
        server.handle(
            &request(PC, Ipv4Addr::new(192, 168, 50, 100), Some(SERVER)),
            NOW,
        );
        let mut release = discover(PC, 9);
        release.options[0] = (option::MESSAGE_TYPE, vec![MessageType::Release as u8]);
        release.ciaddr = Ipv4Addr::new(192, 168, 50, 100);

        let handled = server.handle(&release, NOW + 10);

        assert!(handled.leases_changed);
        assert_eq!(server.active_leases(NOW + 10).count(), 0);
        let again = server.handle(&discover(PC, 10), NOW + 20);
        assert_eq!(reply_of(&again).yiaddr, Ipv4Addr::new(192, 168, 50, 100));
    }

    #[test]
    fn a_declined_address_is_not_offered_again() {
        let mut server = server();
        server.handle(&discover(PC, 7), NOW);
        let mut decline = discover(PC, 7);
        decline.options[0] = (option::MESSAGE_TYPE, vec![MessageType::Decline as u8]);
        decline
            .options
            .push((option::REQUESTED_ADDRESS, vec![192, 168, 50, 100]));
        server.handle(&decline, NOW);

        let offer = server.handle(&discover(PC, 8), NOW);

        assert_eq!(reply_of(&offer).yiaddr, Ipv4Addr::new(192, 168, 50, 101));
    }

    #[test]
    fn answers_an_inform_with_settings_but_no_lease() {
        let mut server = server();
        let mut inform = discover(PC, 7);
        inform.options[0] = (option::MESSAGE_TYPE, vec![MessageType::Inform as u8]);
        inform.ciaddr = Ipv4Addr::new(192, 168, 50, 20);

        let handled = server.handle(&inform, NOW);

        let reply = handled.reply.unwrap();
        assert_eq!(reply.packet.message_type(), Some(MessageType::Ack));
        assert_eq!(reply.packet.yiaddr, Ipv4Addr::UNSPECIFIED);
        assert_eq!(reply.packet.option(option::LEASE_TIME), None);
        assert_eq!(
            reply.packet.option(option::DNS_SERVERS),
            Some(&[1, 1, 1, 1, 8, 8, 8, 8][..])
        );
        assert_eq!(
            reply.to,
            SocketAddrV4::new(Ipv4Addr::new(192, 168, 50, 20), 68)
        );
    }

    #[test]
    fn replies_through_a_relay_agent() {
        let mut server = server();
        let mut relayed = discover(PC, 7);
        relayed.giaddr = Ipv4Addr::new(192, 168, 50, 254);

        let handled = server.handle(&relayed, NOW);

        let reply = handled.reply.unwrap();
        assert_eq!(reply.packet.giaddr, Ipv4Addr::new(192, 168, 50, 254));
        assert_eq!(
            reply.to,
            SocketAddrV4::new(Ipv4Addr::new(192, 168, 50, 254), 67)
        );
    }

    #[test]
    fn ignores_replies_from_other_servers() {
        let mut server = server();
        let mut offer = discover(PC, 7);
        offer.op = BOOT_REPLY;

        assert_eq!(server.handle(&offer, NOW), Handled::default());
    }

    fn reserving(reservations: &[([u8; 6], Ipv4Addr)], reserved_only: bool) -> Server {
        Server::new(
            Config {
                reservations: reservations
                    .iter()
                    .map(|(mac, address)| Reservation {
                        mac: mac.map(|b| format!("{b:02X}")).join("-"),
                        address: *address,
                    })
                    .collect(),
                reserved_only,
                ..config()
            },
            vec![],
        )
    }

    #[test]
    fn a_reserved_device_always_gets_its_address_even_outside_the_pool() {
        let pinned = Ipv4Addr::new(192, 168, 50, 20);
        let mut server = reserving(&[(PC, pinned)], false);

        let mut asking = discover(PC, 7);
        asking
            .options
            .push((option::REQUESTED_ADDRESS, vec![192, 168, 50, 101]));
        let offer = reply_of(&server.handle(&asking, NOW)).clone();
        let ack = server.handle(&request(PC, pinned, Some(SERVER)), NOW);

        assert_eq!(offer.yiaddr, pinned);
        assert_eq!(reply_of(&ack).message_type(), Some(MessageType::Ack));
        assert_eq!(reply_of(&ack).yiaddr, pinned);
    }

    #[test]
    fn a_reserved_address_is_never_given_to_another_device() {
        let mut server = reserving(&[(PHONE, Ipv4Addr::new(192, 168, 50, 100))], false);

        let offer = reply_of(&server.handle(&discover(PC, 7), NOW)).clone();
        let taken = server.handle(&request(PC, Ipv4Addr::new(192, 168, 50, 100), None), NOW);

        assert_eq!(offer.yiaddr, Ipv4Addr::new(192, 168, 50, 101));
        assert_eq!(reply_of(&taken).message_type(), Some(MessageType::Nak));
    }

    #[test]
    fn a_reserved_device_asking_for_another_address_is_refused() {
        let mut server = reserving(&[(PC, Ipv4Addr::new(192, 168, 50, 20))], false);

        let handled = server.handle(
            &request(PC, Ipv4Addr::new(192, 168, 50, 101), Some(SERVER)),
            NOW,
        );

        assert_eq!(reply_of(&handled).message_type(), Some(MessageType::Nak));
    }

    #[test]
    fn reserved_only_mode_ignores_unknown_devices() {
        let mut server = reserving(&[(PHONE, Ipv4Addr::new(192, 168, 50, 20))], true);

        assert_eq!(server.handle(&discover(PC, 7), NOW), Handled::default());
        assert_eq!(
            server.handle(&request(PC, Ipv4Addr::new(192, 168, 50, 100), None), NOW),
            Handled::default()
        );
        assert_eq!(
            reply_of(&server.handle(&discover(PHONE, 8), NOW)).yiaddr,
            Ipv4Addr::new(192, 168, 50, 20)
        );
    }

    #[test]
    fn a_request_from_a_client_without_a_lease_is_refused_only_when_authoritative() {
        let unknown = request(PC, Ipv4Addr::new(192, 168, 50, 100), None);

        let mut authoritative = server();
        assert_eq!(
            reply_of(&authoritative.handle(&unknown, NOW)).message_type(),
            Some(MessageType::Nak)
        );
        assert!(authoritative.leases().is_empty());

        let mut quiet = Server::new(
            Config {
                authoritative: false,
                ..config()
            },
            vec![],
        );
        assert_eq!(quiet.handle(&unknown, NOW), Handled::default());
    }
}
