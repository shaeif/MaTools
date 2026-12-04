//! IP Scanner: checks every address of a target for a device, a chosen
//! number at a time. An address counts as a device when it answers ping or
//! when one of the chosen TCP ports accepts a connection (devices that block
//! ping still show up). The MAC comes from what the PC learned while asking,
//! the vendor from the MAC, the hostname from reverse DNS or else NetBIOS,
//! and the web page title from the first open web port.
//!
//! One scan runs at a time, in a task that publishes each device as it is
//! found. Stopping ends the task and keeps what was found. The last settings
//! are saved in the `scanner` document.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, UNIX_EPOCH};

use matools_host::Host;
use matools_host::probes::{Connect, Echo, EchoOptions};
use matools_netlogic::scan::{Targets, parse_targets};
use matools_netlogic::{html, netbios, oui};
use matools_protocol::scanner::{
    Device, FoundBy, MAX_CONCURRENCY, MAX_UNANSWERED, ScanProgress, ScanSettings, ScanState,
    WEB_PORTS,
};
use matools_protocol::{ErrorReply, Event};
use serde::{Deserialize, Serialize};
use tokio::task::{JoinHandle, JoinSet};

use crate::Service;
use crate::servers::Events;

const SETTINGS_DOCUMENT: &str = "scanner";
/// How long to wait for a ping or a connection.
const TIMEOUT: Duration = Duration::from_secs(1);
/// How long to wait for a name or a web page.
const DETAIL_TIMEOUT: Duration = Duration::from_secs(2);
/// How often progress is published while scanning.
const PROGRESS_EVERY: Duration = Duration::from_millis(250);

#[derive(Clone, Default)]
pub(crate) struct State {
    shared: Arc<Mutex<Shared>>,
}

#[derive(Default)]
struct Shared {
    /// The `scanner` document once read (`Some(None)`: never saved).
    settings: Option<Option<ScanSettings>>,
    /// Counts scans; a scan's task only records while it is the latest.
    generation: u64,
    running: bool,
    task: Option<JoinHandle<()>>,
    progress: ScanProgress,
    devices: Vec<Device>,
    unanswered: Vec<IpAddr>,
    unanswered_capped: bool,
    started_at: Option<u64>,
    finished_at: Option<u64>,
    stopped: bool,
}

impl State {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().expect("scanner")
    }
}

impl Shared {
    fn settings(&mut self, host: &dyn Host) -> Option<ScanSettings> {
        self.settings
            .get_or_insert_with(|| {
                let document = host.load(SETTINGS_DOCUMENT).ok().flatten()?;
                serde_json::from_str::<SettingsDocument>(&document)
                    .ok()
                    .map(|d| d.settings)
            })
            .clone()
    }

    fn state(&mut self, host: &dyn Host) -> ScanState {
        ScanState {
            running: self.running,
            settings: self.settings(host),
            progress: self.progress,
            devices: self.devices.clone(),
            unanswered: self.unanswered.clone(),
            unanswered_capped: self.unanswered_capped,
            started_at: self.started_at,
            finished_at: self.finished_at,
            stopped: self.stopped,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct SettingsDocument {
    version: u32,
    settings: ScanSettings,
}

pub(crate) fn state(service: &Service) -> ScanState {
    service.scanner.lock().state(service.host())
}

pub(crate) async fn start(
    service: &Service,
    settings: ScanSettings,
) -> Result<ScanState, ErrorReply> {
    let targets = parse_targets(&settings.target).map_err(|bad| ErrorReply {
        code: "invalid_target".into(),
        detail: format!("not an address, range or block: {:?}", bad.0),
    })?;
    if !(1..=MAX_CONCURRENCY).contains(&settings.concurrency) {
        return Err(ErrorReply {
            code: "invalid_concurrency".into(),
            detail: format!("{} is not 1 to {MAX_CONCURRENCY}", settings.concurrency),
        });
    }
    if settings.ports.contains(&0) {
        return Err(ErrorReply {
            code: "invalid_ports".into(),
            detail: "port 0 can't be checked".into(),
        });
    }
    let mut ports = settings.ports.clone();
    ports.sort_unstable();
    ports.dedup();
    let settings = ScanSettings {
        target: settings.target.trim().to_string(),
        ports,
        ..settings
    };
    save(service, &settings);

    end_running(service).await;
    let now = millis(service.host());
    let generation = {
        let mut shared = service.scanner.lock();
        shared.settings = Some(Some(settings.clone()));
        shared.generation += 1;
        shared.running = true;
        shared.progress = ScanProgress {
            checked: 0,
            total: targets.len(),
            found: 0,
        };
        shared.devices.clear();
        shared.unanswered.clear();
        shared.unanswered_capped = false;
        shared.started_at = Some(now);
        shared.finished_at = None;
        shared.stopped = false;
        shared.generation
    };
    tracing::info!(target = %settings.target, total = targets.len(), "scan started");
    let task = tokio::spawn(scan(
        Scan {
            host: service.host_handle(),
            state: service.scanner.clone(),
            events: service.events_handle(),
            generation,
            ports: settings.ports.clone().into(),
        },
        targets,
        settings.concurrency as usize,
    ));
    {
        let mut shared = service.scanner.lock();
        if shared.generation == generation && shared.running {
            shared.task = Some(task);
        }
    }
    let now = state(service);
    service.publish(Event::ScannerChanged(now.clone()));
    Ok(now)
}

pub(crate) async fn stop(service: &Service) -> ScanState {
    if end_running(service).await {
        let now = millis(service.host());
        let mut shared = service.scanner.lock();
        shared.stopped = true;
        shared.finished_at = Some(now);
        tracing::info!(checked = %shared.progress.checked, "scan stopped");
    }
    let now = state(service);
    service.publish(Event::ScannerChanged(now.clone()));
    now
}

/// Ends the running scan, if any; returns whether one was running.
async fn end_running(service: &Service) -> bool {
    let (was_running, task) = {
        let mut shared = service.scanner.lock();
        let was_running = shared.running;
        shared.running = false;
        // Its task records nothing more.
        shared.generation += 1;
        (was_running, shared.task.take())
    };
    if let Some(task) = task {
        task.abort();
        let _ = task.await;
    }
    was_running
}

fn save(service: &Service, settings: &ScanSettings) {
    let document = serde_json::to_string_pretty(&SettingsDocument {
        version: 1,
        settings: settings.clone(),
    })
    .expect("scanner settings serialise");
    if let Err(error) = service.host().save(SETTINGS_DOCUMENT, &document) {
        tracing::warn!(%error, "could not save the scanner settings");
    }
}

fn millis(host: &dyn Host) -> u64 {
    host.now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// What a scan's task works with.
struct Scan {
    host: Arc<dyn Host>,
    state: State,
    events: Events,
    generation: u64,
    ports: Arc<[u16]>,
}

impl Scan {
    /// Runs `record` on the shared state if this is still the latest scan.
    fn record<T>(&self, record: impl FnOnce(&mut Shared) -> T) -> Option<T> {
        let mut shared = self.state.lock();
        (shared.generation == self.generation).then(|| record(&mut shared))
    }

    fn publish(&self, event: Event) {
        let _ = self.events.send(event);
    }
}

async fn scan(scan: Scan, targets: Targets, concurrency: usize) {
    let own_macs = own_macs(scan.host.as_ref());
    let mut addresses = targets.iter();
    let mut checks = JoinSet::new();
    let mut last_progress = Instant::now();
    loop {
        while checks.len() < concurrency {
            let Some(address) = addresses.next() else {
                break;
            };
            checks.spawn(check(
                scan.host.clone(),
                address,
                scan.ports.clone(),
                own_macs.get(&address).cloned(),
            ));
        }
        let Some(done) = checks.join_next().await else {
            break;
        };
        let Ok((address, found)) = done else {
            continue;
        };
        let Some((progress, found)) = scan.record(|shared| {
            shared.progress.checked += 1;
            match &found {
                Some(device) => {
                    shared.progress.found += 1;
                    let at = shared
                        .devices
                        .partition_point(|d| d.address < device.address);
                    shared.devices.insert(at, device.clone());
                }
                None if shared.unanswered.len() < MAX_UNANSWERED => {
                    let at = shared.unanswered.partition_point(|a| *a < address);
                    shared.unanswered.insert(at, address);
                }
                None => shared.unanswered_capped = true,
            }
            (shared.progress, found)
        }) else {
            return;
        };
        if let Some(device) = found {
            scan.publish(Event::ScannerFound(device));
        }
        if last_progress.elapsed() >= PROGRESS_EVERY {
            last_progress = Instant::now();
            scan.publish(Event::ScannerProgress(progress));
        }
    }
    let now = millis(scan.host.as_ref());
    let Some(finished) = scan.record(|shared| {
        shared.running = false;
        shared.task = None;
        shared.finished_at = Some(now);
        shared.state(scan.host.as_ref())
    }) else {
        return;
    };
    tracing::info!(found = finished.progress.found, "scan finished");
    scan.publish(Event::ScannerProgress(finished.progress));
    scan.publish(Event::ScannerChanged(finished));
}

/// This PC's own addresses with their adapter's MAC (the PC never learns
/// its own MAC from the network).
fn own_macs(host: &dyn Host) -> HashMap<IpAddr, String> {
    host.adapters()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|adapter| Some((adapter.mac?, adapter.addresses)))
        .flat_map(|(mac, addresses)| {
            addresses
                .into_iter()
                .map(move |a| (IpAddr::V4(a.address), mac.clone()))
        })
        .collect()
}

/// Checks one address: the device found there, if any.
async fn check(
    host: Arc<dyn Host>,
    address: IpAddr,
    ports: Arc<[u16]>,
    own_mac: Option<String>,
) -> (IpAddr, Option<Device>) {
    (address, find(host, address, ports, own_mac).await)
}

/// Pings `address` and tries each port at once; `None` if nothing answered.
async fn find(
    host: Arc<dyn Host>,
    address: IpAddr,
    ports: Arc<[u16]>,
    own_mac: Option<String>,
) -> Option<Device> {
    let mut connects = JoinSet::new();
    for &port in ports.iter() {
        let host = host.clone();
        connects.spawn(async move {
            match host
                .connect_tcp(SocketAddr::new(address, port), TIMEOUT)
                .await
            {
                Ok(Connect::Open { time }) => Some((port, time)),
                _ => None,
            }
        });
    }
    let echo = host
        .echo(
            address,
            EchoOptions {
                timeout: TIMEOUT,
                ..Default::default()
            },
        )
        .await;
    let ping_time = match echo {
        Ok(Echo::Reply { from, time }) if from == address => Some(time),
        _ => None,
    };
    let mut open: Vec<(u16, Duration)> = connects.join_all().await.into_iter().flatten().collect();
    open.sort_unstable();
    let (found_by, time) = match ping_time {
        Some(time) => (FoundBy::Ping, time),
        None => (FoundBy::Tcp, open.iter().map(|(_, time)| *time).min()?),
    };
    let learned_mac = || {
        let mac = host.neighbor_mac(address).ok()??;
        Some(
            mac.iter()
                .map(|b| format!("{b:02X}"))
                .collect::<Vec<_>>()
                .join("-"),
        )
    };
    let mac = own_mac.clone().or_else(learned_mac);
    let open_ports: Vec<u16> = open.into_iter().map(|(port, _)| port).collect();
    let (hostname, web_title) = tokio::join!(
        hostname(host.as_ref(), address),
        web_title(host.as_ref(), address, &open_ports)
    );
    // Asked again after the names and page: when two devices share the
    // address, the PC's ARP entry flips between their MACs.
    let other_macs = match (own_mac, &mac, learned_mac()) {
        (None, Some(first), Some(again)) if again != *first => vec![again],
        _ => vec![],
    };
    Some(Device {
        other_macs,
        address,
        vendor: mac.as_deref().and_then(oui::vendor).map(str::to_string),
        mac,
        response_ms: (time.as_secs_f64() * 10_000.0).round() / 10.0,
        found_by,
        open_ports,
        hostname,
        web_title,
    })
}

/// Reverse DNS, else the NetBIOS name (IPv4).
async fn hostname(host: &dyn Host, address: IpAddr) -> Option<String> {
    if let Ok(Ok(Some(name))) =
        tokio::time::timeout(DETAIL_TIMEOUT, host.reverse_dns(address)).await
    {
        return Some(name);
    }
    if !address.is_ipv4() {
        return None;
    }
    static NEXT_ID: AtomicU16 = AtomicU16::new(1);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let socket = host.bind_udp(SocketAddr::from(([0, 0, 0, 0], 0))).ok()?;
    let to = SocketAddr::new(address, netbios::PORT);
    socket.send_to(&netbios::status_query(id), to).await.ok()?;
    let mut buffer = vec![0u8; 2048];
    tokio::time::timeout(TIMEOUT, async {
        loop {
            let (length, from) = socket.recv_from(&mut buffer).await.ok()?;
            if from == to
                && let Some(name) = netbios::name_from_status(&buffer[..length], id)
            {
                return Some(name);
            }
        }
    })
    .await
    .ok()
    .flatten()
}

/// The title of the page on the first open web port that has one.
async fn web_title(host: &dyn Host, address: IpAddr, open_ports: &[u16]) -> Option<String> {
    for &(port, secure) in WEB_PORTS {
        if !open_ports.contains(&port) {
            continue;
        }
        let to = SocketAddr::new(address, port);
        if let Ok(page) = host.web_page(to, secure, DETAIL_TIMEOUT).await
            && let Some(title) = html::title(&page)
        {
            return Some(title);
        }
    }
    None
}
