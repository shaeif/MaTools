//! Packet Capture: records what passes one interface, through Npcap, with a
//! filter in tcpdump's language. Each capture goes to a new `.pcap` file, if
//! wanted, and its newest packets are kept for the widget to show and
//! analyse. A capture file can be opened in their place. Capturing is one
//! of the service's servers, so it goes on while the widget is closed, until
//! it is stopped or reaches a limit. The settings are kept in the `capture`
//! document.
//!
//! Files are written as the user who started the capture
//! ([`crate::Caller`]), and never in Windows' own folders. Captured traffic
//! can hold secrets: only accounts that may change the PC can start a
//! capture or read its packets, so events carry no packets.

use std::collections::VecDeque;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, UNIX_EPOCH};

use matools_host::adapters::LinkStatus;
use matools_host::files::FilesAs;
use matools_host::frames::{CaptureOptions, CapturedPacket, PacketCapture};
use matools_host::{Files, Host};
use matools_netlogic::capture::{self as logic, Facts, Filter, Note, Stream, Subject, Tracker};
use matools_netlogic::syslog_files::LocalTime;
use matools_protocol::capture::{
    self as wire, CaptureFile, CaptureSettings, CaptureState, Ended, FollowReply, FollowRequest,
    Interface, InterfacesReply, LONGEST_FILTER, MOST_PACKETS, OpenRequest, Packet, PacketReply,
    PacketRequest, PacketsReply, PacketsRequest, SaveReply, SaveRequest, StatisticsReply,
    StatisticsRequest, WHOLE_PACKET,
};
use matools_protocol::service::Server;
use matools_protocol::{ErrorReply, Event};
use tokio::sync::oneshot;

use crate::servers::{self, Events, Opening};
use crate::{Caller, Service};

const DOCUMENT: &str = "capture";
/// How many packets, and bytes of them, are kept to show.
const KEEP_PACKETS: usize = 100_000;
const KEEP_BYTES: usize = 128 * 1024 * 1024;
/// The most of a conversation's data in one reply.
const MOST_FOLLOWED: usize = 512 * 1024;
/// The most conversations, and endpoints, and steps in time, in statistics.
const MOST_LISTED: usize = 200;
const MOST_STEPS: u64 = 120;
/// How much is written to a file at once.
const WRITE_AT_ONCE: usize = 4 * 1024 * 1024;
/// How long stopping waits for the last packets to be written.
const FINISH_WITHIN: Duration = Duration::from_secs(5);

#[derive(Clone, Default)]
pub(crate) struct State {
    shared: Arc<Mutex<Shared>>,
    /// Held while starting, stopping or opening: one at a time, also when
    /// two apps ask at once.
    turn: Arc<tokio::sync::Mutex<()>>,
}

#[derive(Default)]
struct Shared {
    /// The `capture` document once read.
    settings: Option<CaptureSettings>,
    run: u64,
    started_ms: Option<u64>,
    ended_ms: Option<u64>,
    ended: Option<Ended>,
    packets: u64,
    bytes: u64,
    dropped: u64,
    file: Option<CaptureFile>,
    opened: Option<String>,
    partial: bool,
    /// By id, and how many bytes they hold.
    kept: VecDeque<Kept>,
    kept_bytes: usize,
    tracker: Tracker,
    running: Option<Running>,
}

/// A packet held to show.
struct Kept {
    id: u64,
    link_type: i32,
    packet: CapturedPacket,
    source: Box<str>,
    destination: Box<str>,
    protocol: Box<str>,
    info: Box<str>,
    facts: Facts,
    stream: Option<Stream>,
    note: Option<Note>,
}

impl Kept {
    /// Its id, conversation and note come when it is added.
    fn new(link_type: i32, packet: CapturedPacket) -> Kept {
        let decoded = logic::decode(link_type, &packet.data);
        Kept {
            id: 0,
            link_type,
            packet,
            source: decoded.source.into(),
            destination: decoded.destination.into(),
            protocol: decoded.protocol.into(),
            info: decoded.info.into(),
            facts: decoded.facts,
            stream: None,
            note: None,
        }
    }

    fn subject(&self) -> Subject<'_> {
        Subject {
            number: self.id,
            length: self.packet.length,
            source: &self.source,
            destination: &self.destination,
            protocol: &self.protocol,
            info: &self.info,
            facts: &self.facts,
            stream: self.stream,
            note: self.note,
            data: &self.packet.data,
        }
    }

    fn line(&self) -> Packet {
        Packet {
            id: self.id,
            time_us: self.packet.time_us,
            source: self.source.to_string(),
            destination: self.destination.to_string(),
            protocol: self.protocol.to_string(),
            length: self.packet.length,
            info: self.info.to_string(),
            stream: self.stream.map(wire_stream),
            note: self.note.map(wire_note),
        }
    }
}

fn wire_stream(stream: Stream) -> wire::Stream {
    wire::Stream {
        tcp: stream.tcp,
        number: stream.number,
    }
}

fn wire_note(note: Note) -> wire::Note {
    match note {
        Note::Retransmission => wire::Note::Retransmission,
        Note::OutOfOrder => wire::Note::OutOfOrder,
        Note::MissingBefore => wire::Note::MissingBefore,
        Note::DuplicateAck => wire::Note::DuplicateAck,
        Note::ZeroWindow => wire::Note::ZeroWindow,
        Note::KeepAlive => wire::Note::KeepAlive,
        Note::Reset => wire::Note::Reset,
    }
}

/// A capture going on.
struct Running {
    /// Tells it to finish.
    stop: Option<oneshot::Sender<()>>,
    /// Closed once it has finished.
    finished: Option<oneshot::Receiver<()>>,
}

impl State {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().expect("capture")
    }
}

impl Shared {
    fn settings(&mut self, host: &dyn Host) -> &mut CaptureSettings {
        self.settings.get_or_insert_with(|| {
            host.load(DOCUMENT)
                .ok()
                .flatten()
                .and_then(|document| serde_json::from_str(&document).ok())
                .unwrap_or_default()
        })
    }

    fn snapshot(&mut self, host: &dyn Host) -> CaptureState {
        CaptureState {
            npcap: host.npcap_installed(),
            running: self.running.is_some(),
            settings: self.settings(host).clone(),
            run: self.run,
            started_ms: self.started_ms,
            ended_ms: self.ended_ms,
            ended: self.ended,
            packets: self.packets,
            bytes: self.bytes,
            dropped: self.dropped,
            file: self.file.clone(),
            opened: self.opened.clone(),
            kept: self.kept.len() as u64,
            partial: self.partial,
        }
    }

    fn add(&mut self, mut packet: Kept) {
        self.packets += 1;
        self.bytes += u64::from(packet.packet.length);
        self.kept_bytes += packet.packet.data.len();
        packet.id = self.packets;
        let tracked = self.tracker.track(&packet.facts, packet.packet.time_us);
        packet.stream = tracked.stream;
        packet.note = tracked.note;
        if let Some(protocol) = tracked.goes_on {
            packet.protocol = protocol.into();
            packet.facts.protocols.push(protocol);
        }
        self.kept.push_back(packet);
        while self.kept.len() > KEEP_PACKETS || self.kept_bytes > KEEP_BYTES {
            let Some(oldest) = self.kept.pop_front() else {
                break;
            };
            self.kept_bytes -= oldest.packet.data.len();
        }
    }

    /// Starts over, with the settings and counting on.
    fn reset(&mut self) {
        *self = Shared {
            settings: self.settings.take(),
            run: self.run + 1,
            ..Shared::default()
        };
    }
}

pub(crate) fn state(service: &Service) -> CaptureState {
    service.capture.lock().snapshot(service.host())
}

pub(crate) async fn interfaces(service: &Service) -> Result<InterfacesReply, ErrorReply> {
    let host = service.host_handle();
    let (devices, adapters) = blocking(move || Ok((host.capture_devices()?, host.adapters()?)))
        .await
        .map_err(|error| refused("interfaces_unavailable", &error))?;
    let mut interfaces: Vec<(usize, Interface)> = devices
        .into_iter()
        .map(|device| {
            let position = adapters
                .iter()
                .position(|adapter| adapter.id.eq_ignore_ascii_case(&device.id));
            let adapter = position.map(|at| &adapters[at]);
            let interface = Interface {
                name: adapter.map(|a| a.name.clone()),
                address: adapter.and_then(|a| Some(a.addresses.first()?.address.to_string())),
                connected: match adapter {
                    Some(adapter) => adapter.status == LinkStatus::Up,
                    None => device.connected || device.loopback,
                },
                description: device.description,
                loopback: device.loopback,
                id: device.id,
            };
            // The PC's adapters as Windows lists them, then loopback, then
            // the rest: connected ones first, and Windows' inner ones last.
            let place = position.unwrap_or(adapters.len());
            (place, interface)
        })
        .collect();
    interfaces.sort_by_key(|(place, interface)| {
        let other = interface.name.is_none() && !interface.loopback;
        (other, !interface.connected, *place)
    });
    Ok(InterfacesReply {
        interfaces: interfaces.into_iter().map(|(_, i)| i).collect(),
    })
}

pub(crate) async fn start(
    service: &Service,
    caller: &Caller,
    settings: CaptureSettings,
) -> Result<CaptureState, ErrorReply> {
    let settings = checked(settings)?;
    let device = settings.interface_id.clone().ok_or_else(|| ErrorReply {
        code: "interface_not_found".into(),
        detail: "no interface was chosen".into(),
    })?;
    let files = if settings.save {
        Some(files_for(service, caller, &settings.folder)?)
    } else {
        None
    };

    let _turn = service.capture.turn.lock().await;
    finish(service).await;
    let host = service.host_handle();
    let options = CaptureOptions {
        filter: settings.filter.clone(),
        promiscuous: settings.promiscuous,
        snapshot: settings.snapshot.unwrap_or(WHOLE_PACKET),
    };
    let capture = blocking(move || {
        // Npcap's own message for an unknown interface is hard to read.
        if !host
            .capture_devices()?
            .iter()
            .any(|known| known.id == device)
        {
            return Err(io::Error::new(io::ErrorKind::AddrNotAvailable, device));
        }
        host.capture_packets(&device, &options)
    })
    .await
    .map_err(|error| refused("capture_failed", &error))?;

    let now = service.host().now();
    let writer = match files {
        Some(files) => {
            let started = LocalTime::at(now, service.host().utc_offset_seconds());
            let snapshot = settings.snapshot.unwrap_or(WHOLE_PACKET);
            let folder = settings.folder.clone();
            let link_type = capture.link_type;
            let writer = blocking(move || Writer::new(files, folder, started, link_type, snapshot))
                .await
                .map_err(|error| ErrorReply {
                    code: "save_failed".into(),
                    detail: error.to_string(),
                })?;
            Some(writer)
        }
        None => None,
    };

    let (stop, stopping) = oneshot::channel();
    let (finishing, finished) = oneshot::channel();
    let run = {
        let host = service.host();
        let mut shared = service.capture.lock();
        shared.reset();
        shared.settings = Some(settings.clone());
        shared.started_ms = Some(now_ms(host));
        shared.file = writer.as_ref().map(Writer::file);
        shared.running = Some(Running {
            stop: Some(stop),
            finished: Some(finished),
        });
        let document = serde_json::to_string(&settings).expect("capture settings serialise");
        if let Err(error) = host.save(DOCUMENT, &document) {
            tracing::warn!(%error, "could not save the capture settings");
        }
        shared.run
    };
    let recording = record(
        run,
        capture,
        writer,
        Limits::of(&settings),
        stopping,
        service.capture.clone(),
        service.host_handle(),
        service.events_handle(),
        finishing,
    );
    // It listens on no port, so nothing is let in.
    let opening = Opening {
        protocols: Vec::new(),
        interface: None,
    };
    if let Err(error) = servers::start(service, Server::Capture, opening, recording).await {
        service.capture.lock().running = None;
        return Err(error);
    }
    Ok(publish(service))
}

pub(crate) async fn stop(service: &Service) -> CaptureState {
    let _turn = service.capture.turn.lock().await;
    finish(service).await;
    state(service)
}

/// Ends the running capture, if any, once what it has is written.
async fn finish(service: &Service) {
    let finished = {
        let mut shared = service.capture.lock();
        shared.running.as_mut().and_then(|running| {
            if let Some(stop) = running.stop.take() {
                let _ = stop.send(());
            }
            running.finished.take()
        })
    };
    if let Some(finished) = finished
        && tokio::time::timeout(FINISH_WITHIN, finished).await.is_err()
    {
        tracing::warn!("the capture did not finish in time");
    }
    servers::stop(service, Server::Capture).await;
    // Only if it had to be cut off.
    let mut shared = service.capture.lock();
    if shared.running.take().is_some() {
        shared.ended = Some(Ended::Stopped);
        shared.ended_ms = Some(now_ms(service.host()));
    }
}

fn display_filter(text: &str) -> Result<Filter, ErrorReply> {
    let wrong = |detail: String| ErrorReply {
        code: "bad_display_filter".into(),
        detail,
    };
    if text.len() > LONGEST_FILTER {
        return Err(wrong("it is too long".into()));
    }
    Filter::parse(text).map_err(wrong)
}

/// Goes through the packets held, off the runtime: there can be many.
async fn study<T: Send + 'static>(
    service: &Service,
    work: impl FnOnce(&Shared) -> T + Send + 'static,
) -> Result<T, ErrorReply> {
    let state = service.capture.clone();
    tokio::task::spawn_blocking(move || work(&state.lock()))
        .await
        .map_err(|error| ErrorReply {
            code: "capture_failed".into(),
            detail: error.to_string(),
        })
}

pub(crate) async fn packets(
    service: &Service,
    request: PacketsRequest,
) -> Result<PacketsReply, ErrorReply> {
    let filter = display_filter(&request.filter)?;
    study(service, move |shared| {
        let first = shared.kept.partition_point(|kept| kept.id <= request.after);
        let end = match request.before {
            Some(before) => shared.kept.partition_point(|kept| kept.id < before),
            None => shared.kept.len(),
        };
        let mut matching = 0;
        let mut packets = Vec::new();
        for kept in shared.kept.range(first..end.max(first)).rev() {
            if filter.is_empty() || filter.matches(&kept.subject()) {
                matching += 1;
                if packets.len() < MOST_PACKETS {
                    packets.push(kept.line());
                }
            }
        }
        packets.reverse();
        PacketsReply {
            run: shared.run,
            packets,
            matching,
        }
    })
    .await
}

pub(crate) fn packet(service: &Service, request: PacketRequest) -> Result<PacketReply, ErrorReply> {
    let shared = service.capture.lock();
    let kept = shared
        .kept
        .binary_search_by_key(&request.id, |kept| kept.id)
        .ok()
        .and_then(|at| shared.kept.get(at))
        .ok_or_else(|| ErrorReply {
            code: "packet_gone".into(),
            detail: format!("packet {} is no longer kept", request.id),
        })?;
    Ok(PacketReply {
        id: request.id,
        layers: logic::dissect(kept.link_type, &kept.packet.data)
            .layers
            .into_iter()
            .map(|layer| wire::Layer {
                name: layer.name,
                summary: layer.summary,
                start: layer.start,
                length: layer.length,
                fields: layer.fields,
            })
            .collect(),
        data: hex(&kept.packet.data),
    })
}

fn hex(data: &[u8]) -> String {
    use std::fmt::Write;
    data.iter()
        .fold(String::with_capacity(data.len() * 2), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
}

pub(crate) async fn follow(
    service: &Service,
    request: FollowRequest,
) -> Result<FollowReply, ErrorReply> {
    let stream = Stream {
        tcp: request.stream.tcp,
        number: request.stream.number,
    };
    study(service, move |shared| {
        let packets = || {
            shared
                .kept
                .iter()
                .filter(move |kept| kept.stream == Some(stream))
        };
        let (a, b) = packets().next().and_then(|kept| {
            let (source, destination) = kept.facts.addresses?;
            let ports = kept.facts.ports.as_ref()?;
            let named = |address, port| std::net::SocketAddr::new(address, port).to_string();
            Some((
                named(source, ports.source),
                named(destination, ports.destination),
            ))
        })?;
        let (parts, more) = logic::follow(
            packets().map(|kept| (&kept.facts, kept.packet.data.as_slice())),
            MOST_FOLLOWED,
        );
        Some(FollowReply {
            a,
            b,
            parts: parts
                .into_iter()
                .map(|part| wire::Part {
                    from_a: part.first_side,
                    data: hex(&part.data),
                })
                .collect(),
            more,
        })
    })
    .await?
    .ok_or_else(|| ErrorReply {
        code: "packet_gone".into(),
        detail: "the conversation is no longer kept".into(),
    })
}

pub(crate) async fn statistics(
    service: &Service,
    request: StatisticsRequest,
) -> Result<StatisticsReply, ErrorReply> {
    let filter = display_filter(&request.filter)?;
    study(service, move |shared| {
        let mut statistics = logic::Statistics::default();
        for kept in &shared.kept {
            let subject = kept.subject();
            if filter.matches(&subject) {
                statistics.add(&subject, kept.packet.time_us);
            }
        }
        let (step_seconds, over_time) = statistics.over_time(MOST_STEPS);
        StatisticsReply {
            packets: statistics.packets,
            bytes: statistics.bytes,
            duration_us: statistics.duration_us(),
            protocols: statistics
                .protocols()
                .into_iter()
                .map(|share| wire::ProtocolShare {
                    name: share.name.into(),
                    depth: share.depth,
                    packets: share.packets,
                    bytes: share.bytes,
                })
                .collect(),
            conversations: statistics
                .conversations(MOST_LISTED)
                .into_iter()
                .map(|c| wire::Conversation {
                    a: c.a,
                    b: c.b,
                    protocol: c.protocol,
                    stream: c.stream.map(wire_stream),
                    packets_a_to_b: c.packets_a_to_b,
                    bytes_a_to_b: c.bytes_a_to_b,
                    packets_b_to_a: c.packets_b_to_a,
                    bytes_b_to_a: c.bytes_b_to_a,
                    duration_us: c.last_us - c.first_us,
                })
                .collect(),
            endpoints: statistics
                .endpoints(MOST_LISTED)
                .into_iter()
                .map(|e| wire::Endpoint {
                    address: e.address,
                    packets_sent: e.packets_sent,
                    bytes_sent: e.bytes_sent,
                    packets_received: e.packets_received,
                    bytes_received: e.bytes_received,
                })
                .collect(),
            step_seconds,
            over_time: over_time
                .into_iter()
                .map(|step| wire::Step {
                    at: step.at,
                    packets: step.packets,
                    bytes: step.bytes,
                })
                .collect(),
            notes: [
                Note::Retransmission,
                Note::OutOfOrder,
                Note::MissingBefore,
                Note::DuplicateAck,
                Note::ZeroWindow,
                Note::KeepAlive,
                Note::Reset,
            ]
            .into_iter()
            .map(|note| wire::Noted {
                note: wire_note(note),
                packets: statistics.noted(note),
            })
            .filter(|noted| noted.packets > 0)
            .collect(),
        }
    })
    .await
}

/// Refuses while a capture is running: it would lose its packets.
fn not_while_running(service: &Service) -> Result<(), ErrorReply> {
    if service.capture.lock().running.is_some() {
        return Err(ErrorReply {
            code: "capture_running".into(),
            detail: "stop the capture first".into(),
        });
    }
    Ok(())
}

pub(crate) async fn open(
    service: &Service,
    caller: &Caller,
    request: OpenRequest,
) -> Result<CaptureState, ErrorReply> {
    let _turn = service.capture.turn.lock().await;
    not_while_running(service)?;
    let files = caller.files(service)?;
    let path = request.path.trim().to_string();
    let failed = |detail: String| ErrorReply {
        code: "open_failed".into(),
        detail,
    };
    let (folder, name) = path
        .rsplit_once(['\\', '/'])
        .filter(|(_, name)| super::syslog::is_full_windows_path(&path) && !name.is_empty())
        .map(|(folder, name)| (format!("{folder}\\"), name.to_string()))
        .ok_or_else(|| failed("not a full path".into()))?;
    let state = service.capture.clone();
    blocking(move || {
        let (file, _) = files.open_file(Path::new(&folder), &[name])?;
        let opened = logic::open(io::BufReader::new(file), KEEP_PACKETS, KEEP_BYTES)?;
        let packets: Vec<Kept> = opened
            .packets
            .into_iter()
            .map(|packet| {
                Kept::new(
                    packet.link_type,
                    CapturedPacket {
                        time_us: packet.time_us,
                        length: packet.length,
                        data: packet.data,
                    },
                )
            })
            .collect();
        let mut shared = state.lock();
        if shared.running.is_some() {
            return Err(io::Error::other("a capture was started meanwhile"));
        }
        shared.reset();
        shared.opened = Some(path);
        shared.partial = opened.more;
        for packet in packets {
            shared.add(packet);
        }
        Ok(())
    })
    .await
    .map_err(|error| match error.kind() {
        io::ErrorKind::InvalidData => ErrorReply {
            code: "not_a_capture".into(),
            detail: error.to_string(),
        },
        _ => failed(error.to_string()),
    })?;
    Ok(publish(service))
}

pub(crate) async fn clear(service: &Service) -> Result<CaptureState, ErrorReply> {
    let _turn = service.capture.turn.lock().await;
    not_while_running(service)?;
    service.capture.lock().reset();
    Ok(publish(service))
}

pub(crate) async fn save(
    service: &Service,
    caller: &Caller,
    request: SaveRequest,
) -> Result<SaveReply, ErrorReply> {
    let filter = display_filter(&request.filter)?;
    let folder = request.folder.trim().to_string();
    let files = files_for(service, caller, &folder)?;
    let now = LocalTime::at(service.host().now(), service.host().utc_offset_seconds());
    let state = service.capture.clone();
    let saved = blocking(move || {
        let mut writer: Option<Writer> = None;
        let (mut run, mut link_type) = (None, None);
        let (mut last, mut packets) = (0, 0);
        // A part at a time, so a running capture isn't held up.
        loop {
            let mut data = Vec::new();
            {
                let shared = state.lock();
                if *run.get_or_insert(shared.run) != shared.run {
                    return Err(io::Error::other("other packets took their place"));
                }
                let first = shared.kept.partition_point(|kept| kept.id <= last);
                for kept in shared.kept.range(first..) {
                    last = kept.id;
                    if !filter.matches(&kept.subject()) {
                        continue;
                    }
                    // Such a file says once how its packets begin.
                    if *link_type.get_or_insert(kept.link_type) != kept.link_type {
                        return Err(io::Error::new(
                            io::ErrorKind::Unsupported,
                            "packets from different kinds of interface",
                        ));
                    }
                    let packet = &kept.packet;
                    logic::record(&mut data, packet.time_us, &packet.data, packet.length);
                    packets += 1;
                    if data.len() >= WRITE_AT_ONCE {
                        break;
                    }
                }
            }
            let Some(link_type) = link_type.filter(|_| !data.is_empty()) else {
                break;
            };
            let file = match &mut writer {
                Some(file) => file,
                None => writer.insert(Writer::new(
                    files.clone(),
                    folder.clone(),
                    now,
                    link_type,
                    WHOLE_PACKET,
                )?),
            };
            file.write(&data)?;
        }
        Ok(writer.map(|writer| SaveReply {
            file: writer.file(),
            packets,
        }))
    })
    .await
    .map_err(|error| ErrorReply {
        code: if error.kind() == io::ErrorKind::Unsupported {
            "mixed_interfaces".into()
        } else {
            "save_failed".into()
        },
        detail: error.to_string(),
    })?;
    saved.ok_or_else(|| ErrorReply {
        code: "no_packets".into(),
        detail: "no packets to save".into(),
    })
}

/// Files as the caller, to write captures in `folder`, or why not there.
fn files_for(service: &Service, caller: &Caller, folder: &str) -> Result<Arc<FilesAs>, ErrorReply> {
    if !super::syslog::is_full_windows_path(folder) {
        return Err(ErrorReply {
            code: "invalid_folder".into(),
            detail: "not a full path".into(),
        });
    }
    let files = caller.files(service)?;
    if files.system_folder(Path::new(folder)) {
        return Err(ErrorReply {
            code: "system_folder".into(),
            detail: format!("{folder} is in or holds Windows' own folders"),
        });
    }
    Ok(files)
}

/// The settings tidied up, or what is wrong with them.
fn checked(settings: CaptureSettings) -> Result<CaptureSettings, ErrorReply> {
    let settings = CaptureSettings {
        filter: settings.filter.trim().to_string(),
        folder: settings.folder.trim().to_string(),
        ..settings
    };
    let wrong = |code: &str, detail: &str| {
        Err(ErrorReply {
            code: code.into(),
            detail: detail.into(),
        })
    };
    if settings.filter.len() > LONGEST_FILTER {
        return wrong("bad_filter", "the filter is too long");
    }
    if settings
        .snapshot
        .is_some_and(|bytes| !(1..=WHOLE_PACKET).contains(&bytes))
    {
        return wrong("invalid_settings", "bytes per packet out of range");
    }
    if settings.stop_packets == Some(0)
        || settings.stop_seconds == Some(0)
        || settings.stop_megabytes == Some(0)
    {
        return wrong("invalid_settings", "a limit of 0 captures nothing");
    }
    Ok(settings)
}

/// When a capture ends by itself.
struct Limits {
    packets: u64,
    /// Of the capture file, whether it is written or not.
    bytes: u64,
    seconds: Option<u32>,
}

impl Limits {
    fn of(settings: &CaptureSettings) -> Limits {
        Limits {
            packets: settings.stop_packets.unwrap_or(u64::MAX),
            bytes: settings
                .stop_megabytes
                .map_or(u64::MAX, |megabytes| u64::from(megabytes) * 1024 * 1024),
            seconds: settings.stop_seconds,
        }
    }
}

/// The capture file.
struct Writer {
    files: Arc<FilesAs>,
    folder: String,
    name: String,
    size: u64,
}

impl Writer {
    /// Starts a new file. Blocks, as does [`Self::write`].
    fn new(
        files: Arc<FilesAs>,
        folder: String,
        started: LocalTime,
        link_type: i32,
        snapshot: u32,
    ) -> io::Result<Writer> {
        let there = files.list_files(Path::new(&folder))?;
        let name = logic::file_name(started, |name| {
            there
                .iter()
                .any(|file| file.name.eq_ignore_ascii_case(name))
        });
        let mut writer = Writer {
            files,
            folder,
            name,
            size: 0,
        };
        writer.write(&logic::file_header(link_type, snapshot))?;
        Ok(writer)
    }

    fn write(&mut self, data: &[u8]) -> io::Result<()> {
        self.size = self
            .files
            .append_to_file(Path::new(&self.folder), &self.name, data)?;
        Ok(())
    }

    fn file(&self) -> CaptureFile {
        CaptureFile {
            folder: self.folder.clone(),
            name: self.name.clone(),
            size: self.size,
        }
    }
}

/// Records until told to stop, a limit is reached or something fails.
#[allow(clippy::too_many_arguments)]
async fn record(
    run: u64,
    mut capture: PacketCapture,
    mut writer: Option<Writer>,
    limits: Limits,
    mut stopping: oneshot::Receiver<()>,
    state: State,
    host: Arc<dyn Host>,
    events: Events,
    // Dropped, whatever happens, when this ends.
    _finishing: oneshot::Sender<()>,
) -> io::Result<()> {
    let publish = |shared: &mut Shared| {
        let now = shared.snapshot(host.as_ref());
        let _ = events.send(Event::CaptureChanged(now));
    };
    let time_is_up = async {
        match limits.seconds {
            Some(seconds) => tokio::time::sleep(Duration::from_secs(seconds.into())).await,
            None => std::future::pending().await,
        }
    };
    tokio::pin!(time_is_up);
    let mut total = 0;
    let mut size = logic::FILE_HEADER_LENGTH as u64;
    // Why it is ending, while what was captured before that still comes in.
    let mut ending = None;
    let ended = loop {
        let batch = tokio::select! {
            _ = &mut stopping, if ending.is_none() => {
                ending = Some(Ended::Stopped);
                capture.stop();
                continue;
            }
            () = &mut time_is_up, if ending.is_none() => {
                ending = Some(Ended::TimeLimit);
                capture.stop();
                continue;
            }
            batch = capture.next() => batch,
        };
        let Some(batch) = batch else {
            break ending.unwrap_or(Ended::InterfaceGone);
        };
        let mut reached = None;
        let mut taken = Vec::with_capacity(batch.len());
        let mut data = Vec::new();
        for packet in batch {
            let before = data.len();
            logic::record(&mut data, packet.time_us, &packet.data, packet.length);
            let added = (data.len() - before) as u64;
            if size + added > limits.bytes {
                data.truncate(before);
                reached = Some(Ended::SizeLimit);
                break;
            }
            size += added;
            total += 1;
            taken.push(packet);
            if total >= limits.packets {
                reached = Some(Ended::PacketLimit);
                break;
            }
        }
        // Writing and decoding take a while: off the runtime, and to the end
        // even if this is cut off.
        let link_type = capture.link_type;
        let dropped = capture.dropped();
        let shared = state.clone();
        let done = tokio::task::spawn_blocking(move || {
            if let Some(file) = &mut writer
                && !data.is_empty()
            {
                file.write(&data)?;
            }
            let taken: Vec<Kept> = taken
                .into_iter()
                .map(|packet| Kept::new(link_type, packet))
                .collect();
            let mut shared = shared.lock();
            // Not into the capture that took this one's place.
            if shared.run == run {
                shared.file = writer.as_ref().map(Writer::file);
                shared.dropped = dropped;
                for packet in taken {
                    shared.add(packet);
                }
            }
            Ok::<_, io::Error>(writer)
        })
        .await
        .unwrap_or_else(|error| Err(io::Error::other(error)));
        writer = match done {
            Ok(writer) => writer,
            Err(error) => {
                tracing::warn!(%error, "could not write the capture file");
                break Ended::SaveFailed;
            }
        };
        if reached.is_none() {
            publish(&mut state.lock());
        }
        if let Some(reached) = reached {
            break reached;
        }
    };
    capture.stop();
    let mut shared = state.lock();
    shared.dropped = capture.dropped();
    shared.running = None;
    shared.ended = Some(ended);
    shared.ended_ms = Some(now_ms(host.as_ref()));
    tracing::info!(?ended, packets = shared.packets, "capture ended");
    publish(&mut shared);
    Ok(())
}

fn publish(service: &Service) -> CaptureState {
    let now = state(service);
    service.publish(Event::CaptureChanged(now.clone()));
    now
}

/// Why Npcap refused, as a reply; `other` for no reason in particular.
fn refused(other: &str, error: &io::Error) -> ErrorReply {
    ErrorReply {
        code: match error.kind() {
            io::ErrorKind::NotFound => "npcap_missing",
            io::ErrorKind::InvalidInput => "bad_filter",
            io::ErrorKind::AddrNotAvailable => "interface_not_found",
            _ => other,
        }
        .into(),
        detail: error.to_string(),
    }
}

fn now_ms(host: &dyn Host) -> u64 {
    host.now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

async fn blocking<T: Send + 'static>(
    call: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    tokio::task::spawn_blocking(call)
        .await
        .unwrap_or_else(|error| Err(io::Error::other(error)))
}
