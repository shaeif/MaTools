use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::Duration;

use super::FakeHost;
use crate::Probes;
use crate::probes::{Connect, Echo, EchoOptions};
use crate::sockets::BoxFuture;

/// The fake's other devices: who answers what, and how busy the probes got.
#[derive(Debug, Default)]
pub(super) struct Network {
    echo_replies: HashMap<IpAddr, Duration>,
    open_ports: HashMap<SocketAddr, Duration>,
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
    fn echo(&self, to: IpAddr, _options: EchoOptions) -> BoxFuture<'_, io::Result<Echo>> {
        Box::pin(async move {
            let _probe = Probe::start(&self.network, to);
            self.network.lock().expect("fake network").echoes.push(to);
            let delay = self.network.lock().expect("fake network").delay;
            tokio::time::sleep(delay).await;
            let reply = self
                .network
                .lock()
                .expect("fake network")
                .echo_replies
                .get(&to)
                .copied();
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
            Ok(match open {
                Some(time) => Connect::Open { time },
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

    fn reverse_dns(&self, address: IpAddr) -> BoxFuture<'_, io::Result<Option<String>>> {
        Box::pin(async move { Ok(self.network().names.get(&address).cloned()) })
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
        self.network().echo_replies.insert(address, time);
    }

    /// `port` on `address` accepts connections after `time`.
    pub fn set_open_port(&self, address: SocketAddr, time: Duration) {
        self.network().open_ports.insert(address, time);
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
