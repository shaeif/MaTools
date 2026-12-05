use std::collections::HashMap;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc;

use super::FakeHost;
use crate::Sockets;
use crate::sockets::{BoxFuture, UdpSocket};

type Datagram = (Vec<u8>, SocketAddr);

/// The fake's UDP "network": who is bound where, and what was sent.
#[derive(Debug, Default)]
pub(super) struct Udp {
    bound: HashMap<SocketAddr, mpsc::UnboundedSender<Datagram>>,
    in_use: Vec<SocketAddr>,
    sent: Vec<SentDatagram>,
    /// The last port handed out for port 0.
    last_ephemeral: u16,
    /// Devices that answer what is sent to them, by address.
    answers: HashMap<SocketAddr, Responder>,
    /// Addresses Windows has not brought up yet: binding to one fails this
    /// many more times.
    not_ready: HashMap<Ipv4Addr, u32>,
}

/// Makes a device's answer from what was sent to it.
type Respond = dyn Fn(&[u8]) -> Vec<u8> + Send + Sync;

#[derive(Clone)]
struct Responder(Arc<Respond>);

impl std::fmt::Debug for Responder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Responder")
    }
}

/// A datagram the service sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentDatagram {
    pub from: SocketAddr,
    pub to: SocketAddr,
    pub data: Vec<u8>,
}

impl Sockets for FakeHost {
    fn bind_udp(&self, mut local: SocketAddr) -> io::Result<Box<dyn UdpSocket>> {
        let mut udp = self.udp.lock().expect("fake udp");
        if local.port() == 0 {
            // Like Windows: a free port from the dynamic range.
            loop {
                udp.last_ephemeral = udp.last_ephemeral.max(49_151).wrapping_add(1).max(49_152);
                local.set_port(udp.last_ephemeral);
                if !udp.bound.contains_key(&local) && !udp.in_use.contains(&local) {
                    break;
                }
            }
        }
        if let std::net::IpAddr::V4(ip) = local.ip()
            && let Some(left) = udp.not_ready.get_mut(&ip)
            && *left > 0
        {
            *left -= 1;
            return Err(io::Error::new(
                io::ErrorKind::AddrNotAvailable,
                format!("{ip} is not valid in its context yet"),
            ));
        }
        if udp.in_use.contains(&local) || udp.bound.contains_key(&local) {
            return Err(io::Error::new(
                io::ErrorKind::AddrInUse,
                format!("{local} is in use"),
            ));
        }
        let (sender, receiver) = mpsc::unbounded_channel();
        udp.bound.insert(local, sender);
        Ok(Box::new(FakeUdpSocket {
            local,
            udp: self.udp.clone(),
            receiver: tokio::sync::Mutex::new(receiver),
        }))
    }
}

struct FakeUdpSocket {
    local: SocketAddr,
    udp: Arc<Mutex<Udp>>,
    receiver: tokio::sync::Mutex<mpsc::UnboundedReceiver<Datagram>>,
}

impl UdpSocket for FakeUdpSocket {
    fn recv_from<'a>(
        &'a self,
        buffer: &'a mut [u8],
    ) -> BoxFuture<'a, io::Result<(usize, SocketAddr)>> {
        Box::pin(async move {
            let (data, from) = self
                .receiver
                .lock()
                .await
                .recv()
                .await
                .ok_or_else(|| io::Error::from(io::ErrorKind::NotConnected))?;
            let length = data.len().min(buffer.len());
            buffer[..length].copy_from_slice(&data[..length]);
            Ok((length, from))
        })
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        Ok(self.local)
    }

    fn send_to<'a>(&'a self, data: &'a [u8], to: SocketAddr) -> BoxFuture<'a, io::Result<usize>> {
        Box::pin(async move {
            let mut udp = self.udp.lock().expect("fake udp");
            udp.sent.push(SentDatagram {
                from: self.local,
                to,
                data: data.to_vec(),
            });
            if let Some(Responder(respond)) = udp.answers.get(&to)
                && let Some(socket) = udp.bound.get(&self.local)
            {
                let _ = socket.send((respond(data), to));
            }
            Ok(data.len())
        })
    }
}

impl Drop for FakeUdpSocket {
    fn drop(&mut self) {
        if let Ok(mut udp) = self.udp.lock() {
            udp.bound.remove(&self.local);
        }
    }
}

impl FakeHost {
    /// A datagram arrives from the network for `to`. It reaches a socket bound
    /// to that address and port, or to the unspecified address and that
    /// port. Returns whether a socket got it.
    pub fn deliver_udp(&self, from: SocketAddr, to: SocketAddr, data: &[u8]) -> bool {
        let udp = self.udp.lock().expect("fake udp");
        let wildcard = SocketAddr::new(
            match to {
                SocketAddr::V4(_) => std::net::Ipv4Addr::UNSPECIFIED.into(),
                SocketAddr::V6(_) => std::net::Ipv6Addr::UNSPECIFIED.into(),
            },
            to.port(),
        );
        match udp.bound.get(&to).or_else(|| udp.bound.get(&wildcard)) {
            Some(socket) => socket.send((data.to_vec(), from)).is_ok(),
            None => false,
        }
    }

    /// A device at `at` answers every datagram sent to it with what
    /// `respond` makes of it.
    pub fn set_udp_answer(
        &self,
        at: SocketAddr,
        respond: impl Fn(&[u8]) -> Vec<u8> + Send + Sync + 'static,
    ) {
        self.udp
            .lock()
            .expect("fake udp")
            .answers
            .insert(at, Responder(Arc::new(respond)));
    }

    /// Another program holds this address and port, so binding it fails.
    /// Like an address Windows has just been given (still checking it is
    /// not a duplicate): the next `binds` binds to it fail.
    pub fn set_address_not_ready(&self, address: Ipv4Addr, binds: u32) {
        self.udp
            .lock()
            .expect("fake udp")
            .not_ready
            .insert(address, binds);
    }

    pub fn set_udp_in_use(&self, local: SocketAddr) {
        self.udp.lock().expect("fake udp").in_use.push(local);
    }

    /// Whether a socket is bound to this address and port now.
    pub fn udp_bound(&self, local: SocketAddr) -> bool {
        self.udp
            .lock()
            .expect("fake udp")
            .bound
            .contains_key(&local)
    }

    /// Every datagram the service sent, in order.
    pub fn recorded_udp_sent(&self) -> Vec<SentDatagram> {
        self.udp.lock().expect("fake udp").sent.clone()
    }
}
