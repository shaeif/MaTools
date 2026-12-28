//! Internet Sharing: turns Windows' Internet Connection Sharing on and off
//! between two adapters.
//!
//! Windows gives the shared-to adapter an address on a /24 and runs its own
//! DHCP there. The service asks for the adapter's own fixed address, so its
//! devices keep their subnet; an adapter on DHCP (or with an address Windows
//! can't share on) gets Windows' 192.168.137.1. Before sharing, the service
//! notes that adapter's IPv4 settings
//! and pauses the DHCP Server if it serves that adapter; after sharing, it
//! gives the adapter its settings back and starts the DHCP Server again with
//! its saved settings and leases. The note is kept in the `sharing`
//! document, so it survives a restart of the service.

use std::io;
use std::net::Ipv4Addr;
use std::sync::Arc;

use matools_host::Host;
use matools_host::adapters::{AddressSettings, DnsSettings, Ipv4Interface, Ipv4Settings};
use matools_host::sharing::SHARED_ADDRESS;
use matools_netlogic::subnet;
use matools_protocol::ip_config::Adapter;
use matools_protocol::service::Server as ServerName;
use matools_protocol::sharing::{SharingState, StartRequest};
use matools_protocol::{ErrorReply, Event};
use serde::{Deserialize, Serialize};

use crate::Service;

const DOCUMENT: &str = "sharing";

/// One change at a time.
#[derive(Default)]
pub(crate) struct State {
    changing: tokio::sync::Mutex<()>,
}

/// What to undo when sharing ends.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Note {
    version: u32,
    /// The shared-to adapter.
    to: Option<String>,
    /// Its IPv4 settings before sharing.
    before: Option<Before>,
    dhcp_paused: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Before {
    dhcp: bool,
    address: Option<(Ipv4Addr, u8)>,
    gateway: Option<Ipv4Addr>,
    dns_automatic: bool,
    dns: Vec<Ipv4Addr>,
}

impl Before {
    fn of(adapter: &Adapter) -> Before {
        Before {
            dhcp: adapter.dhcp,
            address: adapter.addresses.first().map(|a| (a.address, a.prefix)),
            gateway: adapter.gateway,
            dns_automatic: adapter.dns_automatic,
            dns: adapter.dns.clone(),
        }
    }

    /// The address to share on: the adapter's fixed address if Windows can
    /// use it (ICS takes it as a /24, so .0 and .255 can't be), else
    /// Windows' own.
    fn shared_address(&self) -> Ipv4Addr {
        match self.address {
            Some((address, _)) if !self.dhcp && shareable(address) => address,
            _ => SHARED_ADDRESS,
        }
    }

    fn settings(&self) -> Ipv4Settings {
        Ipv4Settings {
            address: match self.address {
                Some((address, prefix)) if !self.dhcp => AddressSettings::Static {
                    address: Ipv4Interface { address, prefix },
                    gateway: self.gateway,
                },
                _ => AddressSettings::Dhcp,
            },
            dns: if self.dns_automatic && self.dhcp {
                DnsSettings::Automatic
            } else {
                DnsSettings::Manual(self.dns.clone())
            },
        }
    }
}

fn shareable(address: Ipv4Addr) -> bool {
    subnet::is_host_address(address)
        && !address.is_link_local()
        && (1..=254).contains(&address.octets()[3])
}

fn load(host: &dyn Host) -> Note {
    host.load(DOCUMENT)
        .ok()
        .flatten()
        .and_then(|d| serde_json::from_str(&d).ok())
        .unwrap_or_default()
}

fn save(host: &dyn Host, note: &Note) {
    let document = serde_json::to_string(note).expect("sharing note serialises");
    if let Err(error) = host.save(DOCUMENT, &document) {
        tracing::warn!(%error, "could not save the sharing note");
    }
}

pub(crate) async fn state(service: &Service) -> Result<SharingState, ErrorReply> {
    let adapters = crate::tools::ip_config::adapters(service).await?.adapters;
    let host = service.host_handle();
    let status = blocking(host.clone(), |host| host.sharing_status())
        .await
        .map_err(|error| failed("sharing_unavailable", error))?;
    // Windows may spell adapter ids in another case.
    let known = |id: Option<String>| {
        id.and_then(|id| {
            adapters
                .iter()
                .find(|a| a.id.eq_ignore_ascii_case(&id))
                .map(|a| a.id.clone())
        })
    };
    let (from, to) = (known(status.from), known(status.to));
    let on = from.is_some() && to.is_some();
    let address = to
        .as_ref()
        .and_then(|to| adapters.iter().find(|a| &a.id == to))
        .and_then(|a| a.addresses.first())
        .map(|a| a.address);
    let devices = match to.clone() {
        Some(to) => blocking(host.clone(), move |host| host.ipv4_neighbors(&to))
            .await
            .map(|n| n.iter().filter(|&&a| Some(a) != address).count() as u32)
            .unwrap_or(0),
        None => 0,
    };
    Ok(SharingState {
        on,
        from: from.filter(|_| on),
        to: to.filter(|_| on),
        address: address.filter(|_| on),
        devices,
        dhcp_paused: load(service.host()).dhcp_paused,
    })
}

pub(crate) async fn start(
    service: &Service,
    request: StartRequest,
) -> Result<SharingState, ErrorReply> {
    if service.host().asks_permission() {
        // Windows' own calls for it need administrator rights throughout,
        // and the notes to undo it must outlive the app (ADR 0007).
        return Err(ErrorReply {
            code: "sharing_unavailable".into(),
            detail: "Internet Sharing needs the MaTools Service".into(),
        });
    }
    let _changing = service.sharing.changing.lock().await;
    if request.from.eq_ignore_ascii_case(&request.to) {
        return Err(ErrorReply {
            code: "same_adapter".into(),
            detail: "share to another adapter".into(),
        });
    }
    let adapters = crate::tools::ip_config::adapters(service).await?.adapters;
    let find = |id: &str| {
        adapters
            .iter()
            .find(|a| a.id.eq_ignore_ascii_case(id))
            .ok_or_else(|| ErrorReply {
                code: "adapter_not_found".into(),
                detail: format!("no adapter {id}"),
            })
    };
    let (from, to) = (find(&request.from)?.id.clone(), find(&request.to)?);

    let mut note = load(service.host());
    if note.to.as_deref() != Some(to.id.as_str()) {
        // Sharing to another adapter, or not sharing yet: undo for this one.
        note = Note {
            version: 1,
            to: Some(to.id.clone()),
            before: Some(Before::of(to)),
            dhcp_paused: false,
        };
    }
    let dhcp_here = crate::tools::dhcp::state(service)
        .settings
        .is_some_and(|s| s.adapter_id.eq_ignore_ascii_case(&to.id));
    let paused_now = dhcp_here && service.servers.is_running(ServerName::Dhcp);
    if paused_now {
        tracing::info!("pausing the DHCP Server for Internet Sharing");
        crate::tools::dhcp::stop(service).await;
        note.dhcp_paused = true;
    }
    save(service.host(), &note);

    let to_id = to.id.clone();
    let address = note
        .before
        .as_ref()
        .map_or(SHARED_ADDRESS, Before::shared_address);
    let shared = blocking(service.host_handle(), {
        let from = from.clone();
        move |host| host.share(&from, &to_id, address)
    })
    .await;
    if let Err(error) = shared {
        tracing::warn!(%error, "could not turn Internet Sharing on");
        if paused_now {
            note.dhcp_paused = false;
            if let Err(error) = crate::tools::dhcp::start(service, false).await {
                tracing::warn!(?error, "could not start the DHCP Server again");
            }
        }
        save(service.host(), &Note::default());
        return Err(failed("sharing_failed", error));
    }
    tracing::info!(%from, to = %to.id, %address, "Internet Sharing on");
    publish(service).await
}

pub(crate) async fn stop(service: &Service) -> Result<SharingState, ErrorReply> {
    let _changing = service.sharing.changing.lock().await;
    blocking(service.host_handle(), |host| host.stop_sharing())
        .await
        .map_err(|error| failed("sharing_failed", error))?;
    tracing::info!("Internet Sharing off");
    undo(service).await;
    publish(service).await
}

/// Gives the shared-to adapter its settings back and resumes the DHCP
/// Server, if sharing changed them.
async fn undo(service: &Service) {
    let note = load(service.host());
    let giving_back = note.clone();
    if let Err(error) = blocking(service.host_handle(), move |host| {
        give_back(host, &giving_back)
    })
    .await
    {
        tracing::warn!(%error, "could not give the adapter its settings back");
    }
    save(service.host(), &Note::default());
    if note.dhcp_paused {
        tracing::info!("resuming the DHCP Server after Internet Sharing");
        resume_dhcp(service).await;
    }
}

/// How long the DHCP Server waits for the adapter's address to come back.
const RESUME_TRIES: u32 = 20;
const RESUME_INTERVAL: std::time::Duration = std::time::Duration::from_millis(500);

/// Starts the DHCP Server again. Windows first checks the address given
/// back is not a duplicate (about a second), and until then it can't be
/// used: try again for a while.
async fn resume_dhcp(service: &Service) {
    for tries in 1..=RESUME_TRIES {
        match crate::tools::dhcp::start(service, false).await {
            Ok(_) => {
                tracing::info!(tries, "the DHCP Server is serving again");
                return;
            }
            Err(error) if tries < RESUME_TRIES => {
                tracing::debug!(?error, tries, "the address is not back yet");
                tokio::time::sleep(RESUME_INTERVAL).await;
            }
            Err(error) => tracing::warn!(?error, "could not start the DHCP Server again"),
        }
    }
}

/// Gives the shared-to adapter the settings noted before sharing.
fn give_back(host: &dyn Host, note: &Note) -> io::Result<()> {
    match (&note.to, &note.before) {
        (Some(to), Some(before)) => host.set_ipv4(to, &before.settings()),
        _ => Ok(()),
    }
}

/// Uninstalling, with the service stopped: ends the sharing MaTools turned
/// on and gives the adapter its settings back, so nothing stays behind
/// without its note. Sharing turned on outside MaTools has no note and is
/// left alone.
pub(crate) fn end_for_uninstall(host: &dyn Host) -> io::Result<()> {
    let note = load(host);
    if note.to.is_none() {
        return Ok(());
    }
    host.stop_sharing()?;
    tracing::info!("Internet Sharing off");
    give_back(host, &note)?;
    tracing::info!(adapter = ?note.to, "the adapter has its settings back");
    save(host, &Note::default());
    Ok(())
}

/// Whether sharing uses this adapter now (the DHCP Server waits).
pub(crate) async fn shares_to(service: &Service, adapter_id: &str) -> bool {
    blocking(service.host_handle(), |host| host.sharing_status())
        .await
        .ok()
        .and_then(|s| s.to)
        .is_some_and(|to| to.eq_ignore_ascii_case(adapter_id))
}

async fn publish(service: &Service) -> Result<SharingState, ErrorReply> {
    let now = state(service).await?;
    service.publish(Event::SharingChanged(now.clone()));
    Ok(now)
}

async fn blocking<T: Send + 'static>(
    host: Arc<dyn Host>,
    call: impl FnOnce(&dyn Host) -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    tokio::task::spawn_blocking(move || call(host.as_ref()))
        .await
        .unwrap_or_else(|error| Err(io::Error::other(error)))
}

fn failed(code: &str, error: io::Error) -> ErrorReply {
    ErrorReply {
        code: if error.kind() == io::ErrorKind::PermissionDenied {
            "not_allowed".into()
        } else {
            code.into()
        },
        detail: error.to_string(),
    }
}
