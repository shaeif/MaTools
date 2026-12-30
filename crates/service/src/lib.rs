//! The MaTools Service.
//!
//! [`Service`] is the request interface: hand it a [`Request`], get a
//! [`Reply`]; subscribe to its [`Event`]s. Tests drive it in process with the
//! fake host. [`transport`] puts it on the local pipe, and the binary
//! (`main.rs`) runs that either as a Windows service or in a console.
//!
//! Request handling is split by area: [`status`] for the service itself, and
//! one module per tool under [`tools`].

pub(crate) mod kept_rules;
pub(crate) mod resume;
pub(crate) mod servers;
pub mod status;
pub mod tools;
pub mod transport;
pub mod uninstall;

#[cfg(windows)]
pub mod scm;

use std::future::Future;
use std::io;
use std::sync::Arc;
use std::time::SystemTime;

use matools_host::files::FilesAs;
use matools_host::{Host, Rights, User};
use matools_protocol::service::Permission;
use matools_protocol::{ErrorReply, Event, Reply, Request};
use tokio::sync::broadcast;

/// Runs the service on `endpoint` until `stop` completes, for the programs
/// `apps` (any if None).
pub async fn run(
    host: Arc<dyn Host>,
    endpoint: &str,
    apps: Option<Vec<std::path::PathBuf>>,
    stop: impl Future<Output = ()>,
) -> io::Result<()> {
    let service = Service::new(host);
    service.start_up();
    let mut listener = transport::Listener::bind(endpoint)?;
    if let Some(apps) = apps {
        listener = listener.only_apps(apps);
    }
    // Kept firewall rules, and servers running before an update, come back
    // once the service is up.
    tokio::spawn({
        let service = service.clone();
        async move {
            service.put_back_kept_rules().await;
            service.resume_servers().await;
        }
    });
    let served = transport::serve(service.clone(), listener, stop).await;
    service.stop_servers().await;
    service.put_away_kept_rules().await;
    served
}

/// Starts MaTools' engine inside the desktop app, without the service (the
/// Microsoft Store version, ADR 0007): with the user's own rights, on a
/// `host` that has Windows ask before each change. Apps connect with
/// [`transport::attach`]. Call [`close`] before the program ends. Needs a
/// Tokio runtime.
pub fn open_in_app(host: Arc<dyn Host>) -> Arc<Service> {
    let service = Service::new(host);
    service.start_up();
    service
}

/// Stops the servers of an engine started with [`open_in_app`]. Firewall
/// rules stay as they are: changing them would ask the user.
pub async fn close(service: &Service) {
    service.stop_servers().await;
    service.shutdown();
}

/// Who a request came from. It decides whose rights the service has when it
/// works with files in a folder the request chose (the File Server's root,
/// where Syslog and Packet Capture save).
#[derive(Debug, Clone)]
pub enum Caller {
    /// The service itself: requests made in its own process (tests, servers
    /// started again after an update without their user). Its own rights.
    Service,
    /// An app on the pipe: with the rights of its signed-in user.
    User(User),
    /// An app whose user couldn't be found: may not work with files.
    Unknown,
}

impl Caller {
    /// Files as this caller, or why not.
    pub(crate) fn files(&self, service: &Service) -> Result<Arc<FilesAs>, ErrorReply> {
        let user = match self {
            Caller::Service => None,
            Caller::User(user) => Some(user.clone()),
            Caller::Unknown => {
                return Err(ErrorReply {
                    code: "unknown_user".into(),
                    detail: "the service couldn't tell which Windows user asked".into(),
                });
            }
        };
        Ok(Arc::new(FilesAs::new(service.host_handle(), user)))
    }

    /// What this caller may have the service change (ADR 0005): looked up
    /// on every request, so an approval counts at once.
    pub(crate) fn permission(&self, service: &Service) -> Permission {
        match self {
            Caller::Service => Permission::Administrator,
            Caller::User(user) => match service.host().rights(user) {
                Rights::Administrator => Permission::Administrator,
                Rights::Approved => Permission::Approved,
                Rights::ReadOnly => Permission::NotApproved,
            },
            Caller::Unknown => Permission::NotApproved,
        }
    }

    /// Refuses a request that changes the PC from an account that may not.
    fn may_carry_out(&self, service: &Service, request: &Request) -> Result<(), ErrorReply> {
        if !request.changes_pc() || self.permission(service) != Permission::NotApproved {
            return Ok(());
        }
        Err(ErrorReply {
            code: "needs_approval".into(),
            detail: "this Windows account is not an administrator and no administrator has \
                     approved it (Network Configuration Operators)"
                .into(),
        })
    }
}

/// A change the user said No to at Windows' prompt gets one code, whatever
/// the tool calls its failures.
fn declined(error: ErrorReply) -> ErrorReply {
    if error.detail.contains(matools_host::elevation::DECLINED) {
        ErrorReply {
            code: "permission_declined".into(),
            ..error
        }
    } else {
        error
    }
}

/// The File Server's state for an account that may only read.
fn without_password(
    mut state: matools_protocol::tftp::TftpState,
) -> matools_protocol::tftp::TftpState {
    if let Some(settings) = &mut state.settings {
        settings.password.clear();
    }
    state
}

/// Whether an event holds something only accounts that may change the PC
/// can see.
pub(crate) fn sensitive(event: &Event) -> bool {
    matches!(event, Event::SyslogMessage(_) | Event::TftpChanged(_))
}

/// A [`sensitive`] event as an account that may only read gets it, if at all.
pub(crate) fn for_reading_only(event: Event) -> Option<Event> {
    match event {
        Event::SyslogMessage(_) => None,
        Event::TftpChanged(state) => Some(Event::TftpChanged(without_password(state))),
        other => Some(other),
    }
}

/// How many unread events a slow app may fall behind before it misses some.
const EVENT_BACKLOG: usize = 256;

/// The running service: shared state plus the host it acts on.
pub struct Service {
    host: Arc<dyn Host>,
    started_at: SystemTime,
    events: broadcast::Sender<Event>,
    ip_config: tools::ip_config::State,
    presets: tools::presets::State,
    servers: servers::Servers,
    syslog: tools::syslog::State,
    dhcp: tools::dhcp::State,
    tftp: tools::tftp::State,
    scanner: tools::scanner::State,
    pings: tools::pings::State,
    trace: tools::trace::State,
    wol: tools::wol::State,
    ports: tools::ports::State,
    traffic: tools::traffic::State,
    wifi: tools::wifi::State,
    speed: tools::speed::State,
    sharing: tools::sharing::State,
    neighbors: tools::neighbors::State,
    capture: tools::capture::State,
}

impl Service {
    pub fn new(host: Arc<dyn Host>) -> Arc<Self> {
        let started_at = host.now();
        let (events, _) = broadcast::channel(EVENT_BACKLOG);
        Arc::new(Service {
            host,
            started_at,
            events,
            ip_config: Default::default(),
            presets: Default::default(),
            servers: Default::default(),
            syslog: Default::default(),
            dhcp: Default::default(),
            tftp: Default::default(),
            scanner: Default::default(),
            pings: Default::default(),
            trace: Default::default(),
            wol: Default::default(),
            ports: Default::default(),
            traffic: Default::default(),
            wifi: Default::default(),
            speed: Default::default(),
            sharing: Default::default(),
            neighbors: Default::default(),
            capture: Default::default(),
        })
    }

    /// Carries out one request from the service itself ([`Caller::Service`]).
    pub async fn handle(&self, request: Request) -> Result<Reply, ErrorReply> {
        self.handle_from(&Caller::Service, request).await
    }

    /// Carries out one request, and logs it: what was asked, how it ended
    /// and how long it took.
    pub async fn handle_from(
        &self,
        caller: &Caller,
        request: Request,
    ) -> Result<Reply, ErrorReply> {
        let method = request.method();
        let started = std::time::Instant::now();
        let reply = self.answer(caller, request).await.map_err(declined);
        log_request(&method, started.elapsed(), &reply);
        reply
    }

    async fn answer(&self, caller: &Caller, request: Request) -> Result<Reply, ErrorReply> {
        caller.may_carry_out(self, &request)?;
        match request {
            Request::ServiceStatus => Ok(Reply::ServiceStatus(status::status(self, caller))),
            Request::RunningServers => Ok(Reply::RunningServers(
                matools_protocol::service::RunningServersReply {
                    running: self.servers.running(),
                },
            )),
            Request::RememberServers => Ok(Reply::RunningServers(
                matools_protocol::service::RunningServersReply {
                    running: resume::remember(self),
                },
            )),
            Request::IpConfigAdapters => tools::ip_config::adapters(self)
                .await
                .map(Reply::IpConfigAdapters),
            Request::IpConfigApply(request) => tools::ip_config::apply(self, request)
                .await
                .map(Reply::IpConfigApplied),
            Request::IpConfigRenew(request) => tools::ip_config::renew(self, request)
                .await
                .map(Reply::IpConfigRenewed),
            Request::IpConfigAddAddress(request) => tools::extra_ips::add(self, request)
                .await
                .map(Reply::IpConfigAdapters),
            Request::IpConfigRemoveAddress(request) => tools::extra_ips::remove(self, request)
                .await
                .map(Reply::IpConfigAdapters),
            Request::IpConfigRemoveExtraAddresses(request) => {
                tools::extra_ips::remove_extra(self, request)
                    .await
                    .map(Reply::IpConfigAdapters)
            }
            Request::IpConfigCheckAddress(request) => {
                tools::ip_config::check_address(self, request)
                    .await
                    .map(Reply::IpConfigAddressChecked)
            }
            Request::IpConfigPresets => tools::presets::list(self).map(Reply::IpConfigPresets),
            Request::IpConfigSavePreset(request) => {
                tools::presets::save(self, request).map(Reply::IpConfigPresets)
            }
            Request::IpConfigRenamePreset(request) => {
                tools::presets::rename(self, request).map(Reply::IpConfigPresets)
            }
            Request::IpConfigDeletePreset(request) => {
                tools::presets::delete(self, request).map(Reply::IpConfigPresets)
            }
            Request::FirewallState => tools::firewall::state(self).await.map(Reply::FirewallState),
            Request::FirewallSetGroup(switch) => tools::firewall::set_group(self, switch)
                .await
                .map(Reply::FirewallState),
            Request::FirewallOpenPort(request) => tools::firewall::open_port(self, request)
                .await
                .map(Reply::FirewallState),
            Request::FirewallClosePort(request) => tools::firewall::close_port(self, request)
                .await
                .map(Reply::FirewallState),
            Request::FirewallPing => tools::ping::get(self).await.map(Reply::FirewallPing),
            Request::FirewallSetPing(settings) => tools::ping::set(self, settings)
                .await
                .map(Reply::FirewallPing),
            Request::SyslogState => Ok(Reply::SyslogState(tools::syslog::state(self))),
            Request::SyslogStart(request) => tools::syslog::start(self, caller, request)
                .await
                .map(Reply::SyslogState),
            Request::SyslogStop => Ok(Reply::SyslogState(tools::syslog::stop(self).await)),
            Request::SyslogSetSaving(saving) => {
                tools::syslog::set_saving(self, caller, saving).map(Reply::SyslogState)
            }
            Request::SyslogMessages => Ok(Reply::SyslogMessages(tools::syslog::messages(self))),
            Request::DhcpState => Ok(Reply::DhcpState(tools::dhcp::state(self))),
            Request::DhcpSaveSettings(settings) => tools::dhcp::save_settings(self, settings)
                .await
                .map(Reply::DhcpState),
            Request::DhcpStart => tools::dhcp::start(self, true).await.map(Reply::DhcpState),
            Request::DhcpStartAnyway => tools::dhcp::start(self, false).await.map(Reply::DhcpState),
            Request::DhcpStop => Ok(Reply::DhcpState(tools::dhcp::stop(self).await)),
            Request::DhcpLeases => Ok(Reply::DhcpLeases(tools::dhcp::leases(self))),
            Request::TftpState => {
                let mut state = tools::tftp::state(self);
                if self.reads_only(caller) {
                    state = without_password(state);
                }
                Ok(Reply::TftpState(state))
            }
            Request::TftpSaveSettings(settings) => {
                tools::tftp::save_settings(self, caller, settings)
                    .await
                    .map(Reply::TftpState)
            }
            Request::TftpStart => tools::tftp::start(self, caller).await.map(Reply::TftpState),
            Request::TftpStop => Ok(Reply::TftpState(tools::tftp::stop(self).await)),
            Request::ScannerState => Ok(Reply::ScannerState(tools::scanner::state(self))),
            Request::ScannerStart(settings) => tools::scanner::start(self, settings)
                .await
                .map(Reply::ScannerState),
            Request::ScannerStop => Ok(Reply::ScannerState(tools::scanner::stop(self).await)),
            Request::PingState => Ok(Reply::PingState(tools::pings::state(self))),
            Request::PingAdd(request) => {
                tools::pings::add(self, request).await.map(Reply::PingState)
            }
            Request::PingRemove(request) => {
                Ok(Reply::PingState(tools::pings::remove(self, request.id)))
            }
            Request::PingSetInterval(request) => {
                tools::pings::set_interval(self, request.interval_ms).map(Reply::PingState)
            }
            Request::TraceState => Ok(Reply::TraceState(tools::trace::state(self))),
            Request::TraceStart(request) => tools::trace::start(self, request)
                .await
                .map(Reply::TraceState),
            Request::TraceStop => Ok(Reply::TraceState(tools::trace::stop(self).await)),
            Request::WolState => Ok(Reply::WolState(tools::wol::state(self))),
            Request::WolSave(request) => tools::wol::save(self, request).map(Reply::WolState),
            Request::WolRemove(request) => {
                Ok(Reply::WolState(tools::wol::remove(self, request.id)))
            }
            Request::WolWake(request) => tools::wol::wake(self, request).await.map(Reply::WolState),
            Request::PortsState => Ok(Reply::PortsState(tools::ports::state(self))),
            Request::PortsCheck(request) => tools::ports::check(self, request)
                .await
                .map(Reply::PortsState),
            Request::PortsStop => Ok(Reply::PortsState(tools::ports::stop(self).await)),
            Request::PortsListening => tools::ports::listening(self).map(Reply::PortsListening),
            Request::DnsLookup(request) => tools::dns::lookup(self, request)
                .await
                .map(Reply::DnsLookup),
            Request::TrafficState => Ok(Reply::TrafficState(tools::traffic::state(self))),
            Request::TrafficPublicIp => tools::traffic::public_ip(self)
                .await
                .map(Reply::TrafficPublicIp),
            Request::HostsState => tools::hosts::state(self).await.map(Reply::HostsState),
            Request::HostsSave(request) => tools::hosts::save(self, request)
                .await
                .map(Reply::HostsSaved),
            Request::SpeedState => Ok(Reply::SpeedState(tools::speed::state(self))),
            Request::SpeedRun(request) => tools::speed::run(self, request)
                .await
                .map(Reply::SpeedState),
            Request::SpeedStop => Ok(Reply::SpeedState(tools::speed::stop(self).await)),
            Request::SpeedServerStart(request) => tools::speed::server_start(self, request)
                .await
                .map(Reply::SpeedState),
            Request::SpeedServerStop => {
                Ok(Reply::SpeedState(tools::speed::server_stop(self).await))
            }
            Request::SharingState => tools::sharing::state(self).await.map(Reply::SharingState),
            Request::SharingStart(request) => tools::sharing::start(self, request)
                .await
                .map(Reply::SharingState),
            Request::SharingStop => tools::sharing::stop(self).await.map(Reply::SharingState),
            Request::NeighborsState => Ok(Reply::NeighborsState(tools::neighbors::state(self))),
            Request::NeighborsStart(request) => tools::neighbors::start(self, request)
                .await
                .map(Reply::NeighborsState),
            Request::NeighborsStop => Ok(Reply::NeighborsState(tools::neighbors::stop(self).await)),
            Request::NeighborsSetProtocols(request) => Ok(Reply::NeighborsState(
                tools::neighbors::set_protocols(self, request),
            )),
            Request::NeighborsSetAnnounce(request) => Ok(Reply::NeighborsState(
                tools::neighbors::set_announce(self, request).await,
            )),
            Request::CaptureState => Ok(Reply::CaptureState(tools::capture::state(self))),
            Request::CaptureInterfaces => tools::capture::interfaces(self)
                .await
                .map(Reply::CaptureInterfaces),
            Request::CaptureStart(settings) => tools::capture::start(self, caller, settings)
                .await
                .map(Reply::CaptureState),
            Request::CaptureStop => Ok(Reply::CaptureState(tools::capture::stop(self).await)),
            Request::CapturePackets(request) => tools::capture::packets(self, request)
                .await
                .map(Reply::CapturePackets),
            Request::CapturePacket(request) => {
                tools::capture::packet(self, request).map(Reply::CapturePacket)
            }
            Request::CaptureOpen(request) => tools::capture::open(self, caller, request)
                .await
                .map(Reply::CaptureState),
            Request::CaptureSave(request) => tools::capture::save(self, caller, request)
                .await
                .map(Reply::CaptureSaved),
            Request::CaptureClear => tools::capture::clear(self).await.map(Reply::CaptureState),
            Request::CaptureFollow(request) => tools::capture::follow(self, request)
                .await
                .map(Reply::CaptureFollow),
            Request::CaptureStatistics(request) => tools::capture::statistics(self, request)
                .await
                .map(Reply::CaptureStatistics),
            Request::WifiState => tools::wifi::state(self).await.map(Reply::WifiState),
            Request::WifiScan => tools::wifi::scan(self).await.map(Reply::WifiState),
            Request::WifiPassword => tools::wifi::password(self).await.map(Reply::WifiPassword),
            Request::WifiDisconnect => tools::wifi::disconnect(self).await.map(Reply::WifiState),
            Request::RoutingState => tools::routing::state(self).await.map(Reply::RoutingState),
            Request::RoutingAdd(route) => tools::routing::add(self, route)
                .await
                .map(Reply::RoutingState),
            Request::RoutingUpdate(request) => tools::routing::update(self, request)
                .await
                .map(Reply::RoutingState),
            Request::RoutingRemove(route) => tools::routing::remove(self, route)
                .await
                .map(Reply::RoutingState),
            Request::RoutingSetInterface(request) => tools::routing::set_interface(self, request)
                .await
                .map(Reply::RoutingState),
            Request::FirewallRules => tools::rules::list(self).await.map(Reply::FirewallRules),
            Request::FirewallAddRule(rule) => tools::rules::add(self, rule)
                .await
                .map(Reply::FirewallRules),
            Request::FirewallUpdateRule(request) => tools::rules::update(self, *request)
                .await
                .map(Reply::FirewallRules),
            Request::FirewallEnableRule(request) => tools::rules::enable(self, request)
                .await
                .map(Reply::FirewallRules),
            Request::FirewallRemoveRule(rule) => tools::rules::remove(self, rule)
                .await
                .map(Reply::FirewallRules),
            Request::FirewallRemoveIdleRules => tools::rules::remove_idle(self)
                .await
                .map(Reply::FirewallRules),
            Request::QuickFix(request) => tools::quick::fix(self, request.fix)
                .await
                .map(Reply::QuickFixed),
            Request::PingSetRunning(request) => Ok(Reply::PingState(
                tools::pings::set_running(self, request.running).await,
            )),
        }
    }

    fn reads_only(&self, caller: &Caller) -> bool {
        caller.permission(self) == Permission::NotApproved
    }

    /// Stops every running server and removes its firewall rule. Called
    /// when the service stops, whatever the reason (an update, uninstalling
    /// the Store version, which only stops the service, or shutting down),
    /// so no MaTools server rule stays open without its server. Servers
    /// remembered for an update ([`Request::RememberServers`]) start again
    /// from that record.
    pub async fn stop_servers(&self) {
        use matools_protocol::service::Server;
        for server in self.servers.running() {
            match server {
                Server::Dhcp => {
                    let _ = tools::dhcp::stop(self).await;
                }
                Server::Tftp => {
                    let _ = tools::tftp::stop(self).await;
                }
                Server::Syslog => {
                    let _ = tools::syslog::stop(self).await;
                }
                Server::Neighbors => {
                    let _ = tools::neighbors::stop(self).await;
                }
                Server::Iperf => {
                    let _ = tools::speed::server_stop(self).await;
                }
                Server::Capture => {
                    let _ = tools::capture::stop(self).await;
                }
            }
            tracing::info!(?server, "server stopped with the service");
        }
    }

    /// Notes and removes the firewall rules the user keeps (Allow ping,
    /// opened ports), as the service stops (see [`kept_rules`]).
    pub async fn put_away_kept_rules(&self) {
        kept_rules::put_away(self).await;
    }

    /// Puts back the rules [`Self::put_away_kept_rules`] noted, as the
    /// service starts.
    pub async fn put_back_kept_rules(&self) {
        kept_rules::put_back(self).await;
    }

    /// Starts again the servers that were running when the setup program
    /// stopped the service for an update (see [`Request::RememberServers`]).
    pub async fn resume_servers(&self) {
        resume::resume(self).await;
    }

    /// Gets the service going: removes firewall rules left by servers that
    /// aren't running, then starts watching (see [`Self::start_watching`]).
    /// Needs a Tokio runtime.
    pub fn start_up(self: &Arc<Self>) {
        servers::remove_leftover_rules(self);
        self.start_watching();
    }

    /// Starts watching the PC for changes the apps want to hear about (e.g.
    /// adapters), publishing an event for each. Needs a Tokio runtime; the
    /// watchers stop when the service is dropped.
    pub fn start_watching(self: &Arc<Self>) {
        tools::ip_config::watch(self);
        tools::traffic::watch(self);
        tools::wifi::watch(self);
    }

    /// Receives every event published from now on.
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    /// Sends an event to every subscriber. Having none is fine.
    pub fn publish(&self, event: Event) {
        let _ = self.events.send(event);
    }

    /// Tells connected apps the service is going away. Call before exiting.
    pub fn shutdown(&self) {
        tracing::info!("service stopping");
        tools::traffic::save_now(self);
        self.publish(Event::ServiceStopping);
    }

    pub fn host(&self) -> &dyn Host {
        self.host.as_ref()
    }

    /// How long the DHCP Server listens for a Foreign DHCP server before
    /// starting (2 seconds). Tests shorten it.
    pub fn set_dhcp_probe_wait(&self, wait: std::time::Duration) {
        self.dhcp.set_probe_wait(wait);
    }

    /// The event sender, for tasks that outlive a request (servers).
    pub(crate) fn events_handle(&self) -> servers::Events {
        self.events.clone()
    }

    /// The host, to move into blocking calls (`spawn_blocking`).
    pub(crate) fn host_handle(&self) -> Arc<dyn Host> {
        self.host.clone()
    }
}

/// Requests the widgets send over and over to show what is going on (and
/// which change nothing): logged only at `trace`, so the log keeps to what
/// was done.
const READS: [&str; 19] = [
    "rules",
    "status",
    "servers",
    "state",
    "adapters",
    "presets",
    "ping",
    "messages",
    "leases",
    "listening",
    "sample",
    "result",
    "check_address",
    "public_ip",
    "interfaces",
    "packets",
    "packet",
    "follow",
    "statistics",
];

fn log_request(method: &str, took: std::time::Duration, reply: &Result<Reply, ErrorReply>) {
    let ms = took.as_millis() as u64;
    let read = method
        .rsplit_once('.')
        .is_some_and(|(_, action)| READS.contains(&action));
    match reply {
        // Asked again every few seconds until it is allowed; the Wi-Fi tool
        // notes it once.
        Err(error) if error.code == "location_denied" => {
            tracing::trace!(method, ms, "request refused")
        }
        Err(error) => tracing::warn!(
            method,
            ms,
            code = %error.code,
            detail = %error.detail,
            "request failed"
        ),
        Ok(_) if read => tracing::trace!(method, ms, "request done"),
        Ok(_) => tracing::info!(method, ms, "request done"),
    }
}
