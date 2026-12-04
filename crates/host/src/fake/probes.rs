use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::Duration;

use super::FakeHost;
use crate::Probes;
use crate::probes::{Connect, Echo, EchoOptions, UdpAnswer};
use crate::sockets::BoxFuture;

/// Answers a datagram by what it says.
type Answer = dyn Fn(&[u8]) -> UdpAnswer + Send + Sync;

/// A scripted UDP server.
#[derive(Clone)]
struct Responder(std::sync::Arc<Answer>);

impl std::fmt::Debug for Responder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Responder")
    }
}

/// The fake's other devices: who answers what, and how busy the probes got.
#[derive(Debug, Default)]
pub(super) struct Network {
    /// Echo answers in turn (`None`: no answer); the last one stays.
    echo_replies: HashMap<IpAddr, Vec<Option<Duration>>>,
    /// The routers on the way to an address (`None`: one that stays
    /// silent), for echoes with a hop limit.
    routes: HashMap<IpAddr, Vec<Option<IpAddr>>>,
    /// What names resolve to.
    addresses: HashMap<String, Vec<IpAddr>>,
    open_ports: HashMap<SocketAddr, Duration>,
    /// TCP ports that refuse connections.
    closed_ports: std::collections::HashSet<SocketAddr>,
    /// How UDP ports answer; silent if not here.
    udp_ports: HashMap<SocketAddr, UdpAnswer>,
    /// UDP servers that answer each datagram by what it says.
    udp_servers: HashMap<SocketAddr, Responder>,
    /// Every UDP probe sent: where, and what.
    udp_probes: Vec<(SocketAddr, Vec<u8>)>,
    /// The MACs learned for an address, in turn; the last one stays.
    neighbors: HashMap<IpAddr, Vec<[u8; 6]>>,
    names: HashMap<IpAddr, String>,
    /// Pages by address and whether HTTPS.
    pages: HashMap<(SocketAddr, bool), Vec<u8>>,
    /// How long every probe takes (real time, so probes overlap).
    delay: Duration,
    /// Addresses being probed now, with how many probes each.
    in_flight: HashMap<IpAddr, usize>,
    max_in_flight: usize,
    echoes: Vec<IpAddr>,
}

impl Probes for FakeHost {
    fn echo(&self, to: IpAddr, options: EchoOptions) -> BoxFuture<'_, io::Result<Echo>> {
        Box::pin(async move {
            let _probe = Probe::start(&self.network, to);
            self.network().echoes.push(to);
            let delay = self.network().delay;
            tokio::time::sleep(delay).await;
            let mut network = self.network();
            if let Some(ttl) = options.ttl
                && let Some(route) = network.routes.get(&to)
                && usize::from(ttl) <= route.len()
            {
                return Ok(match route[usize::from(ttl) - 1] {
                    Some(from) => Echo::TtlExpired {
                        from,
                        time: Duration::from_millis(u64::from(ttl)),
                    },
                    None => Echo::NoAnswer,
                });
            }
            let reply = match network.echo_replies.get_mut(&to) {
                Some(answers) if answers.len() > 1 => answers.remove(0),
                Some(answers) => answers.first().copied().flatten(),
                None => None,
            };
            Ok(match reply {
                Some(time) => Echo::Reply { from: to, time },
                None => Echo::NoAnswer,
            })
        })
    }

    fn connect_tcp(
        &self,
        to: SocketAddr,
        _timeout: Duration,
    ) -> BoxFuture<'_, io::Result<Connect>> {
        Box::pin(async move {
            let _probe = Probe::start(&self.network, to.ip());
            let delay = self.network.lock().expect("fake network").delay;
            tokio::time::sleep(delay).await;
            let open = self
                .network
                .lock()
                .expect("fake network")
                .open_ports
                .get(&to)
                .copied();
            let closed = self.network().closed_ports.contains(&to);
            Ok(match open {
                Some(time) => Connect::Open { time },
                None if closed => Connect::Refused,
                None => Connect::NoAnswer,
            })
        })
    }

    fn neighbor_mac(&self, address: IpAddr) -> io::Result<Option<[u8; 6]>> {
        let mut network = self.network();
        let Some(macs) = network.neighbors.get_mut(&address) else {
            return Ok(None);
        };
        Ok(if macs.len() > 1 {
            Some(macs.remove(0))
        } else {
            macs.first().copied()
        })
    }

    fn resolve<'a>(&'a self, name: &'a str) -> BoxFuture<'a, io::Result<Vec<IpAddr>>> {
        Box::pin(async move {
            self.network()
                .addresses
                .get(&name.to_ascii_lowercase())
                .cloned()
                .ok_or_else(|| {
                    io::Error::new(io::ErrorKind::NotFound, format!("no such host {name}"))
                })
        })
    }

    fn reverse_dns(&self, address: IpAddr) -> BoxFuture<'_, io::Result<Option<String>>> {
        Box::pin(async move { Ok(self.network().names.get(&address).cloned()) })
    }

    fn probe_udp<'a>(
        &'a self,
        to: SocketAddr,
        payload: &'a [u8],
        _timeout: Duration,
    ) -> BoxFuture<'a, io::Result<UdpAnswer>> {
        Box::pin(async move {
            let _probe = Probe::start(&self.network, to.ip());
            let delay = self.network().delay;
            tokio::time::sleep(delay).await;
            let mut network = self.network();
            network.udp_probes.push((to, payload.to_vec()));
            if let Some(Responder(server)) = network.udp_servers.get(&to).cloned() {
                drop(network);
                return Ok(server(payload));
            }
            Ok(network
                .udp_ports
                .get(&to)
                .cloned()
                .unwrap_or(UdpAnswer::NoAnswer))
        })
    }

    fn web_page(
        &self,
        to: SocketAddr,
        secure: bool,
        _timeout: Duration,
    ) -> BoxFuture<'_, io::Result<Vec<u8>>> {
        Box::pin(async move {
            self.network()
                .pages
                .get(&(to, secure))
                .cloned()
                .ok_or_else(|| io::Error::from(io::ErrorKind::ConnectionRefused))
        })
    }
}

/// Counts an address as being probed until dropped.
struct Probe<'a> {
    network: &'a Mutex<Network>,
    address: IpAddr,
}

impl<'a> Probe<'a> {
    fn start(network: &'a Mutex<Network>, address: IpAddr) -> Self {
        let mut n = network.lock().expect("fake network");
        *n.in_flight.entry(address).or_default() += 1;
        n.max_in_flight = n.max_in_flight.max(n.in_flight.len());
        Probe { network, address }
    }
}

impl Drop for Probe<'_> {
    fn drop(&mut self) {
        if let Ok(mut n) = self.network.lock()
            && let Some(count) = n.in_flight.get_mut(&self.address)
        {
            *count -= 1;
            if *count == 0 {
                n.in_flight.remove(&self.address);
            }
        }
    }
}

impl FakeHost {
    /// `address` answers pings after `time`.
    pub fn set_echo_reply(&self, address: IpAddr, time: Duration) {
        self.network()
            .echo_replies
            .insert(address, vec![Some(time)]);
    }

    /// `address` answers pings with each of `answers` in turn (`None`: no
    /// answer), then the last one for good.
    pub fn set_echo_answers(&self, address: IpAddr, answers: &[Option<Duration>]) {
        self.network()
            .echo_replies
            .insert(address, answers.to_vec());
    }

    /// The routers between this PC and `address`, nearest first (`None`:
    /// one that doesn't answer). An echo whose hop limit runs out at a
    /// router gets "time exceeded" from it after as many milliseconds as
    /// hops.
    pub fn set_route(&self, address: IpAddr, routers: &[Option<IpAddr>]) {
        self.network().routes.insert(address, routers.to_vec());
    }

    /// `name` resolves to `addresses`.
    pub fn set_dns(&self, name: &str, addresses: &[IpAddr]) {
        self.network()
            .addresses
            .insert(name.to_ascii_lowercase(), addresses.to_vec());
    }

    /// `port` on `address` accepts connections after `time`.
    pub fn set_open_port(&self, address: SocketAddr, time: Duration) {
        self.network().open_ports.insert(address, time);
    }

    /// TCP connections to `address` are refused: nothing listens there.
    pub fn set_closed_port(&self, address: SocketAddr) {
        self.network().closed_ports.insert(address);
    }

    /// UDP datagrams to `address` get this answer (unset: silence).
    pub fn set_udp_port(&self, address: SocketAddr, answer: UdpAnswer) {
        self.network().udp_ports.insert(address, answer);
    }

    /// UDP datagrams to `address` are answered by `server`, from what they
    /// say (e.g. a DNS server echoing the query's id).
    pub fn set_udp_server(
        &self,
        address: SocketAddr,
        server: impl Fn(&[u8]) -> UdpAnswer + Send + Sync + 'static,
    ) {
        self.network()
            .udp_servers
            .insert(address, Responder(std::sync::Arc::new(server)));
    }

    /// Every UDP probe sent, in order: where, and its payload.
    pub fn recorded_udp_probes(&self) -> Vec<(SocketAddr, Vec<u8>)> {
        self.network().udp_probes.clone()
    }

    /// The PC has learned `mac` for `address`.
    pub fn set_neighbor(&self, address: IpAddr, mac: [u8; 6]) {
        self.network().neighbors.insert(address, vec![mac]);
    }

    /// Two devices answer for `address`: each read of what the PC learned
    /// gives the next of `macs`, then the last one.
    pub fn set_neighbors_in_turn(&self, address: IpAddr, macs: &[[u8; 6]]) {
        self.network().neighbors.insert(address, macs.to_vec());
    }

    /// Reverse DNS names `address` `name`.
    pub fn set_reverse_dns(&self, address: IpAddr, name: &str) {
        self.network().names.insert(address, name.into());
    }

    /// `to` serves `page` at `/`, over HTTPS when `secure`.
    pub fn set_web_page(&self, to: SocketAddr, secure: bool, page: &[u8]) {
        self.network().pages.insert((to, secure), page.to_vec());
    }

    /// Every probe takes this long, in real time. Lets tests see how many
    /// addresses are probed at once.
    pub fn set_probe_delay(&self, delay: Duration) {
        self.network().delay = delay;
    }

    /// The most addresses that were being probed at the same moment.
    pub fn recorded_max_addresses_in_flight(&self) -> usize {
        self.network().max_in_flight
    }

    /// Every address an echo request was sent to, in order.
    pub fn recorded_echoes(&self) -> Vec<IpAddr> {
        self.network().echoes.clone()
    }

    fn network(&self) -> std::sync::MutexGuard<'_, Network> {
        self.network.lock().expect("fake network")
    }
}
