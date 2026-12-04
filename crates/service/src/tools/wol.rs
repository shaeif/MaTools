//! Wake-on-LAN: saved devices kept in the `wol` document (in the service's
//! data folder, so every user of the PC sees the same list), and magic
//! packets sent as UDP broadcasts.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::UNIX_EPOCH;

use matools_host::Host;
use matools_netlogic::wol::{format_mac, magic_packet, parse_mac};
use matools_protocol::wol::{SaveDevice, Wake, WolDevice, WolState};
use matools_protocol::{ErrorReply, Event};
use serde::{Deserialize, Serialize};

use crate::Service;

const DOCUMENT: &str = "wol";

#[derive(Clone, Default)]
pub(crate) struct State {
    /// The `wol` document once read.
    saved: Arc<Mutex<Option<Saved>>>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Saved {
    version: u32,
    last_id: u64,
    devices: Vec<WolDevice>,
}

impl State {
    fn lock(&self, host: &dyn Host) -> SavedGuard<'_> {
        let mut guard = self.saved.lock().expect("wol");
        if guard.is_none() {
            let saved = match host.load(DOCUMENT) {
                Ok(Some(text)) => serde_json::from_str(&text).unwrap_or_else(|error| {
                    tracing::warn!(%error, "the saved Wake-on-LAN devices could not be read");
                    Saved::default()
                }),
                Ok(None) => Saved::default(),
                Err(error) => {
                    tracing::warn!(%error, "the saved Wake-on-LAN devices could not be read");
                    Saved::default()
                }
            };
            *guard = Some(saved);
        }
        SavedGuard(guard)
    }
}

struct SavedGuard<'a>(MutexGuard<'a, Option<Saved>>);

impl SavedGuard<'_> {
    fn get(&mut self) -> &mut Saved {
        self.0.as_mut().expect("loaded")
    }
}

impl Saved {
    fn state(&self) -> WolState {
        WolState {
            devices: self.devices.clone(),
        }
    }
}

pub(crate) fn state(service: &Service) -> WolState {
    service.wol.lock(service.host()).get().state()
}

pub(crate) fn save(service: &Service, request: SaveDevice) -> Result<WolState, ErrorReply> {
    let name = request.name.trim().to_string();
    if name.is_empty() {
        return Err(error("invalid_name", "a saved device needs a name".into()));
    }
    let mac = format_mac(mac_of(&request.mac)?);
    check_target(request.address, request.port)?;
    let now = {
        let mut guard = service.wol.lock(service.host());
        let saved = guard.get();
        match request.id {
            Some(id) => {
                let device = saved
                    .devices
                    .iter_mut()
                    .find(|d| d.id == id)
                    .ok_or_else(|| error("unknown_device", format!("no saved device {id}")))?;
                device.name = name;
                device.mac = mac;
                device.address = request.address;
                device.port = request.port;
            }
            None => {
                saved.last_id += 1;
                saved.devices.push(WolDevice {
                    id: saved.last_id,
                    name,
                    mac,
                    address: request.address,
                    port: request.port,
                    last_woken_at: None,
                });
            }
        }
        write(service, saved);
        saved.state()
    };
    service.publish(Event::WolChanged(now.clone()));
    Ok(now)
}

pub(crate) fn remove(service: &Service, id: u64) -> WolState {
    let now = {
        let mut guard = service.wol.lock(service.host());
        let saved = guard.get();
        saved.devices.retain(|d| d.id != id);
        write(service, saved);
        saved.state()
    };
    service.publish(Event::WolChanged(now.clone()));
    now
}

pub(crate) async fn wake(service: &Service, request: Wake) -> Result<WolState, ErrorReply> {
    let mac = mac_of(&request.mac)?;
    check_target(request.address, request.port)?;
    let to = SocketAddr::new(request.address, request.port);
    let socket = service
        .host()
        .bind_udp(SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)))
        .map_err(|e| error("send_failed", format!("could not open a socket: {e}")))?;
    socket
        .send_to(&magic_packet(mac), to)
        .await
        .map_err(|e| error("send_failed", format!("could not send to {to}: {e}")))?;
    tracing::info!(mac = %format_mac(mac), %to, "magic packet sent");
    let woken_at = service
        .host()
        .now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let mac = format_mac(mac);
    let (now, changed) = {
        let mut guard = service.wol.lock(service.host());
        let saved = guard.get();
        let mut changed = false;
        for device in saved.devices.iter_mut().filter(|d| d.mac == mac) {
            device.last_woken_at = Some(woken_at);
            changed = true;
        }
        if changed {
            write(service, saved);
        }
        (saved.state(), changed)
    };
    if changed {
        service.publish(Event::WolChanged(now.clone()));
    }
    Ok(now)
}

fn mac_of(text: &str) -> Result<[u8; 6], ErrorReply> {
    parse_mac(text).ok_or_else(|| error("invalid_mac", format!("{text:?} is not a MAC address")))
}

/// Magic packets are IPv4 broadcasts (or sent straight to an IPv4
/// address); port 0 can't be sent to.
fn check_target(address: IpAddr, port: u16) -> Result<(), ErrorReply> {
    if !address.is_ipv4() || address.is_unspecified() {
        return Err(error(
            "invalid_address",
            format!("{address} is not an IPv4 address to send to"),
        ));
    }
    if port == 0 {
        return Err(error("invalid_port", "port 0 can't be sent to".into()));
    }
    Ok(())
}

fn write(service: &Service, saved: &mut Saved) {
    saved.version = 1;
    let document = serde_json::to_string_pretty(saved).expect("wol devices serialise");
    if let Err(error) = service.host().save(DOCUMENT, &document) {
        tracing::warn!(%error, "could not save the Wake-on-LAN devices");
    }
}

fn error(code: &str, detail: String) -> ErrorReply {
    ErrorReply {
        code: code.into(),
        detail,
    }
}
