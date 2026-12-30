//! The language spoken between the MaTools Service and the desktop app.
//!
//! Every message is one line of compact JSON (newline-delimited JSON).
//!
//! - The app sends a [`RequestEnvelope`]: `{"id":1,"method":"service.status"}`.
//! - The service answers with [`ServiceMessage::Reply`] carrying the same `id`,
//!   and may push [`ServiceMessage::Event`]s at any time.
//!
//! Each area (the service itself, then one module per tool) keeps its own
//! parameter, reply and event types in its own module. The enums in this file
//! only list them.

pub mod capture;
pub mod dhcp;
pub mod dns;
pub mod firewall;
pub mod hosts;
pub mod ip_config;
pub mod neighbors;
pub mod ping;
pub mod ports;
pub mod quick;
pub mod routing;
pub mod scanner;
pub mod service;
pub mod sharing;
pub mod speed;
pub mod syslog;
pub mod tftp;
pub mod traffic;
pub mod wifi;
pub mod wol;

use serde::{Deserialize, Serialize};

/// Bumped whenever a change would break an older app or service.
///
/// Adding a new request, event or an optional (`#[serde(default)]`) field is
/// not a breaking change and does not bump this.
pub const PROTOCOL_VERSION: u32 = 1;

/// The local address the service listens on and the app connects to.
#[cfg(windows)]
pub const DEFAULT_ENDPOINT: &str = r"\\.\pipe\matools-service";

/// The local address the service listens on and the app connects to.
///
/// Outside Windows a Unix socket is used, so the app and service can be run
/// together during development.
#[cfg(not(windows))]
pub const DEFAULT_ENDPOINT: &str = "/tmp/matools-service.sock";

/// A request from the app to the service.
///
/// The wire name (`method`) is `<area>.<action>`, e.g. `service.status`,
/// `ping.start`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method", content = "params")]
pub enum Request {
    #[serde(rename = "service.status")]
    ServiceStatus,
    /// Which servers are running now.
    #[serde(rename = "service.servers")]
    RunningServers,
    /// Remembers the running servers so they start again when the service
    /// next starts, soon (the setup program asks this before an update).
    /// Replies [`Reply::RunningServers`] with the servers remembered.
    #[serde(rename = "service.remember_servers")]
    RememberServers,
    /// The PC's adapters and their address settings.
    #[serde(rename = "ip_config.adapters")]
    IpConfigAdapters,
    /// Change an adapter's address and DNS settings.
    #[serde(rename = "ip_config.apply")]
    IpConfigApply(ip_config::ApplyRequest),
    /// Ask the DHCP server for a new lease.
    #[serde(rename = "ip_config.renew")]
    IpConfigRenew(ip_config::AdapterRequest),
    /// Whether another device answers on an address.
    #[serde(rename = "ip_config.check_address")]
    IpConfigCheckAddress(ip_config::CheckAddressRequest),
    /// Extra IPs: adds a fixed address next to the main one. Replies
    /// [`Reply::IpConfigAdapters`], as do the two requests below.
    #[serde(rename = "ip_config.add_address")]
    IpConfigAddAddress(ip_config::AddAddressRequest),
    /// Removes an extra address; the main one can't be.
    #[serde(rename = "ip_config.remove_address")]
    IpConfigRemoveAddress(ip_config::RemoveAddressRequest),
    /// Removes every extra address, keeping the main one.
    #[serde(rename = "ip_config.remove_extra_addresses")]
    IpConfigRemoveExtraAddresses(ip_config::AdapterRequest),
    /// The saved Presets.
    #[serde(rename = "ip_config.presets")]
    IpConfigPresets,
    /// Save address settings as a new Preset.
    #[serde(rename = "ip_config.save_preset")]
    IpConfigSavePreset(ip_config::SavePresetRequest),
    #[serde(rename = "ip_config.rename_preset")]
    IpConfigRenamePreset(ip_config::RenamePresetRequest),
    #[serde(rename = "ip_config.delete_preset")]
    IpConfigDeletePreset(ip_config::DeletePresetRequest),
    /// Whether this PC answers pings.
    #[serde(rename = "firewall.ping")]
    FirewallPing,
    /// Allow or block ping, for these Network profiles.
    #[serde(rename = "firewall.set_ping")]
    FirewallSetPing(firewall::PingSettings),

    /// Quick Actions' firewall switches and opened ports. Every
    /// `firewall.*` request below replies [`Reply::FirewallState`].
    #[serde(rename = "firewall.state")]
    FirewallState,
    #[serde(rename = "firewall.set_group")]
    FirewallSetGroup(firewall::GroupSwitch),
    #[serde(rename = "firewall.open_port")]
    FirewallOpenPort(firewall::OpenPort),
    #[serde(rename = "firewall.close_port")]
    FirewallClosePort(firewall::ClosePort),
    /// The syslog receiver's state.
    #[serde(rename = "syslog.state")]
    SyslogState,
    /// Start (or move) the syslog receiver.
    #[serde(rename = "syslog.start")]
    SyslogStart(syslog::StartRequest),
    #[serde(rename = "syslog.stop")]
    SyslogStop,
    /// Change how messages are saved to files.
    #[serde(rename = "syslog.set_saving")]
    SyslogSetSaving(syslog::SaveSettings),
    /// The messages received so far.
    #[serde(rename = "syslog.messages")]
    SyslogMessages,
    /// The DHCP Server's state.
    #[serde(rename = "dhcp.state")]
    DhcpState,
    /// Save the DHCP Server's settings; a running server reloads them.
    #[serde(rename = "dhcp.save_settings")]
    DhcpSaveSettings(dhcp::DhcpSettings),
    /// Start serving with the saved settings, unless a Foreign DHCP server
    /// answers on the interface first: then the reply names it in
    /// `foreign_server` and the server stays stopped.
    #[serde(rename = "dhcp.start")]
    DhcpStart,
    /// Starts without checking for a Foreign DHCP server.
    #[serde(rename = "dhcp.start_anyway")]
    DhcpStartAnyway,
    #[serde(rename = "dhcp.stop")]
    DhcpStop,
    /// The leases in use now.
    #[serde(rename = "dhcp.leases")]
    DhcpLeases,
    /// The TFTP Server's state and recent transfers.
    #[serde(rename = "tftp.state")]
    TftpState,
    /// Save the TFTP Server's settings; a running server uses them at once.
    #[serde(rename = "tftp.save_settings")]
    TftpSaveSettings(tftp::TftpSettings),
    /// Start serving with the saved settings.
    #[serde(rename = "tftp.start")]
    TftpStart,
    #[serde(rename = "tftp.stop")]
    TftpStop,
    /// The IP Scanner's state and the devices found by the last scan.
    #[serde(rename = "scanner.state")]
    ScannerState,
    /// Start a scan (stopping one that is running); its settings are saved
    /// for next time.
    #[serde(rename = "scanner.start")]
    ScannerStart(scanner::ScanSettings),
    /// Stop the running scan, keeping what it found.
    #[serde(rename = "scanner.stop")]
    ScannerStop,
    /// The targets being pinged and how they answer.
    #[serde(rename = "ping.state")]
    PingState,
    /// Start pinging an address or host name.
    #[serde(rename = "ping.add")]
    PingAdd(ping::AddTarget),
    #[serde(rename = "ping.remove")]
    PingRemove(ping::RemoveTarget),
    /// How often every target is pinged.
    #[serde(rename = "ping.set_interval")]
    PingSetInterval(ping::SetInterval),
    /// Stop all (or start all again).
    #[serde(rename = "ping.set_running")]
    PingSetRunning(ping::SetRunning),
    /// The latest traceroute.
    #[serde(rename = "trace.state")]
    TraceState,
    /// Trace the route to a target (stopping a trace that is running).
    #[serde(rename = "trace.start")]
    TraceStart(ping::TraceRequest),
    #[serde(rename = "trace.stop")]
    TraceStop,
    /// The saved Wake-on-LAN devices.
    #[serde(rename = "wol.state")]
    WolState,
    /// Save a new device, or change a saved one.
    #[serde(rename = "wol.save")]
    WolSave(wol::SaveDevice),
    #[serde(rename = "wol.remove")]
    WolRemove(wol::RemoveDevice),
    /// Send a magic packet.
    #[serde(rename = "wol.wake")]
    WolWake(wol::Wake),
    /// The latest port check.
    #[serde(rename = "ports.state")]
    PortsState,
    /// Check ports on a host (stopping a check that is running).
    #[serde(rename = "ports.check")]
    PortsCheck(ports::PortCheckRequest),
    #[serde(rename = "ports.stop")]
    PortsStop,
    /// The ports this PC listens on and their programs.
    #[serde(rename = "ports.listening")]
    PortsListening,

    /// Looks a name up on several DNS servers at once. Replies
    /// [`Reply::DnsLookup`].
    #[serde(rename = "dns.lookup")]
    DnsLookup(dns::LookupRequest),

    /// Every adapter's speeds over the last minute and today's totals.
    #[serde(rename = "traffic.state")]
    TrafficState,
    /// Asks an outside DNS service for this PC's public IP address. Only
    /// ever sent when the user asks.
    #[serde(rename = "traffic.public_ip")]
    TrafficPublicIp,

    /// The Wi-Fi connection and the networks around. Replies
    /// [`Reply::WifiState`].
    #[serde(rename = "wifi.state")]
    WifiState,
    /// Scans for networks, then replies [`Reply::WifiState`].
    #[serde(rename = "wifi.scan")]
    WifiScan,
    /// The saved password of the connected network. Replies
    /// [`Reply::WifiPassword`].
    #[serde(rename = "wifi.password")]
    WifiPassword,
    /// Leaves the connected network. Replies [`Reply::WifiState`].
    #[serde(rename = "wifi.disconnect")]
    WifiDisconnect,

    /// The hosts file's entries. Replies [`Reply::HostsState`].
    #[serde(rename = "hosts.state")]
    HostsState,
    /// Backs the hosts file up, then saves the entries. Replies
    /// [`Reply::HostsSaved`].
    #[serde(rename = "hosts.save")]
    HostsSave(hosts::SaveRequest),

    /// The latest Speed Test. Replies [`Reply::SpeedState`].
    #[serde(rename = "speed.state")]
    SpeedState,
    /// Starts an iperf3 test, ending any running one; progress follows as
    /// [`Event::SpeedChanged`]. Replies [`Reply::SpeedState`].
    #[serde(rename = "speed.run")]
    SpeedRun(speed::TestRequest),
    /// Stops the running test. Replies [`Reply::SpeedState`].
    #[serde(rename = "speed.stop")]
    SpeedStop,
    /// Starts this PC's iperf3 server (all interfaces, TCP and UDP) with
    /// its firewall rule. Replies [`Reply::SpeedState`].
    #[serde(rename = "speed.server_start")]
    SpeedServerStart(speed::ServerStartRequest),
    /// Stops the iperf3 server and removes its rule. Replies
    /// [`Reply::SpeedState`].
    #[serde(rename = "speed.server_stop")]
    SpeedServerStop,

    /// Whether Internet Sharing is on, between which adapters. Replies
    /// [`Reply::SharingState`].
    #[serde(rename = "sharing.state")]
    SharingState,
    /// Shares one adapter's internet with the devices on another, pausing
    /// the DHCP Server if it serves that adapter. Replies
    /// [`Reply::SharingState`].
    #[serde(rename = "sharing.start")]
    SharingStart(sharing::StartRequest),
    /// Turns sharing off, gives the shared-to adapter its old settings back
    /// and resumes a paused DHCP Server. Replies [`Reply::SharingState`].
    #[serde(rename = "sharing.stop")]
    SharingStop,

    /// Neighbor Discovery: whether it listens, and the neighbors heard.
    /// Replies [`Reply::NeighborsState`].
    #[serde(rename = "neighbors.state")]
    NeighborsState,
    /// Listens for neighbors on an adapter, forgetting those heard
    /// elsewhere. Replies [`Reply::NeighborsState`].
    #[serde(rename = "neighbors.start")]
    NeighborsStart(neighbors::StartRequest),
    /// Stops listening; the neighbors heard stay until they expire.
    /// Replies [`Reply::NeighborsState`].
    #[serde(rename = "neighbors.stop")]
    NeighborsStop,
    /// Chooses the protocols listened to. Replies [`Reply::NeighborsState`].
    #[serde(rename = "neighbors.set_protocols")]
    NeighborsSetProtocols(neighbors::ProtocolsRequest),
    /// Turns announcing this PC by LLDP on or off; remembered. Replies
    /// [`Reply::NeighborsState`].
    #[serde(rename = "neighbors.set_announce")]
    NeighborsSetAnnounce(neighbors::AnnounceRequest),

    /// Packet Capture: whether it runs, its settings and counts. Replies
    /// [`Reply::CaptureState`].
    #[serde(rename = "capture.state")]
    CaptureState,
    /// What can be captured on. Replies [`Reply::CaptureInterfaces`].
    #[serde(rename = "capture.interfaces")]
    CaptureInterfaces,
    /// Starts a capture, ending any running one; its settings are saved for
    /// next time. Replies [`Reply::CaptureState`].
    #[serde(rename = "capture.start")]
    CaptureStart(capture::CaptureSettings),
    /// Replies [`Reply::CaptureState`].
    #[serde(rename = "capture.stop")]
    CaptureStop,
    /// The packets captured. Replies [`Reply::CapturePackets`].
    #[serde(rename = "capture.packets")]
    CapturePackets(capture::PacketsRequest),
    /// One packet in full. Replies [`Reply::CapturePacket`].
    #[serde(rename = "capture.packet")]
    CapturePacket(capture::PacketRequest),
    /// Shows a capture file's packets instead of the last capture's. Not
    /// while one is running. Replies [`Reply::CaptureState`].
    #[serde(rename = "capture.open")]
    CaptureOpen(capture::OpenRequest),
    /// Writes the packets held, or some of them, to a new file. Replies
    /// [`Reply::CaptureSaved`].
    #[serde(rename = "capture.save")]
    CaptureSave(capture::SaveRequest),
    /// Forgets the packets held. Not while a capture is running. Replies
    /// [`Reply::CaptureState`].
    #[serde(rename = "capture.clear")]
    CaptureClear,
    /// A conversation's data. Replies [`Reply::CaptureFollow`].
    #[serde(rename = "capture.follow")]
    CaptureFollow(capture::FollowRequest),
    /// Replies [`Reply::CaptureStatistics`].
    #[serde(rename = "capture.statistics")]
    CaptureStatistics(capture::StatisticsRequest),

    /// The PC's routes and its adapters' forwarding. Every `routing.*`
    /// request replies [`Reply::RoutingState`].
    #[serde(rename = "routing.state")]
    RoutingState,
    #[serde(rename = "routing.add")]
    RoutingAdd(routing::RouteSettings),
    #[serde(rename = "routing.update")]
    RoutingUpdate(routing::UpdateRouteRequest),
    #[serde(rename = "routing.remove")]
    RoutingRemove(routing::RouteSettings),
    /// Turns forwarding on or off for an adapter and sets its metric.
    #[serde(rename = "routing.set_interface")]
    RoutingSetInterface(routing::SetInterfaceRequest),

    /// Every Windows Firewall rule. Each request about rules replies
    /// [`Reply::FirewallRules`].
    #[serde(rename = "firewall.rules")]
    FirewallRules,
    #[serde(rename = "firewall.add_rule")]
    FirewallAddRule(firewall::Rule),
    #[serde(rename = "firewall.update_rule")]
    FirewallUpdateRule(Box<firewall::UpdateRuleRequest>),
    #[serde(rename = "firewall.enable_rule")]
    FirewallEnableRule(firewall::EnableRuleRequest),
    #[serde(rename = "firewall.remove_rule")]
    FirewallRemoveRule(firewall::Rule),
    /// Removes the rules kept for MaTools' servers that aren't running.
    #[serde(rename = "firewall.remove_idle_rules")]
    FirewallRemoveIdleRules,

    /// Runs a network fix (Quick Actions). Replies [`Reply::QuickFixed`].
    #[serde(rename = "quick.fix")]
    QuickFix(quick::FixRequest),
}

impl Request {
    /// The wire name, e.g. `dhcp.start`: what the log calls the request.
    pub fn method(&self) -> String {
        serde_json::to_value(self)
            .ok()
            .and_then(|value| value.get("method")?.as_str().map(str::to_owned))
            .unwrap_or_default()
    }

    /// Whether the request changes the PC (its network settings, firewall,
    /// hosts file, servers or shared presets) or reveals a secret (the
    /// Wi-Fi password, captured traffic). The service carries these out only for accounts
    /// that may (see [`service::Permission`]); everything else, which only
    /// reads or probes the network, is open to every account.
    pub fn changes_pc(&self) -> bool {
        use Request::*;
        match self {
            RememberServers
            | IpConfigApply(_)
            | IpConfigRenew(_)
            | IpConfigAddAddress(_)
            | IpConfigRemoveAddress(_)
            | IpConfigRemoveExtraAddresses(_)
            | IpConfigSavePreset(_)
            | IpConfigRenamePreset(_)
            | IpConfigDeletePreset(_)
            | FirewallSetPing(_)
            | FirewallSetGroup(_)
            | FirewallOpenPort(_)
            | FirewallClosePort(_)
            | SyslogStart(_)
            | SyslogStop
            | SyslogSetSaving(_)
            | DhcpSaveSettings(_)
            | DhcpStart
            | DhcpStartAnyway
            | DhcpStop
            | TftpSaveSettings(_)
            | TftpStart
            | TftpStop
            | WifiPassword
            | WifiDisconnect
            | HostsSave(_)
            | SpeedServerStart(_)
            | SpeedServerStop
            | SharingStart(_)
            | SharingStop
            | RoutingAdd(_)
            | RoutingUpdate(_)
            | RoutingRemove(_)
            | RoutingSetInterface(_)
            | FirewallAddRule(_)
            | FirewallUpdateRule(_)
            | FirewallEnableRule(_)
            | FirewallRemoveRule(_)
            | FirewallRemoveIdleRules
            | QuickFix(_)
            | CaptureStart(_)
            | CaptureStop
            | CapturePackets(_)
            | CapturePacket(_)
            | CaptureOpen(_)
            | CaptureSave(_)
            | CaptureClear
            | CaptureFollow(_)
            | CaptureStatistics(_) => true,
            ServiceStatus
            | RunningServers
            | IpConfigAdapters
            | IpConfigCheckAddress(_)
            | IpConfigPresets
            | FirewallPing
            | FirewallState
            | FirewallRules
            | RoutingState
            | SyslogState
            | SyslogMessages
            | DhcpState
            | DhcpLeases
            | TftpState
            | ScannerState
            | ScannerStart(_)
            | ScannerStop
            | PingState
            | PingAdd(_)
            | PingRemove(_)
            | PingSetInterval(_)
            | PingSetRunning(_)
            | TraceState
            | TraceStart(_)
            | TraceStop
            | WolState
            | WolSave(_)
            | WolRemove(_)
            | WolWake(_)
            | PortsState
            | PortsCheck(_)
            | PortsStop
            | PortsListening
            | DnsLookup(_)
            | TrafficState
            | TrafficPublicIp
            | WifiState
            | WifiScan
            | HostsState
            | SpeedState
            | SpeedRun(_)
            | SpeedStop
            | SharingState
            | NeighborsState
            | NeighborsStart(_)
            | NeighborsStop
            | NeighborsSetProtocols(_)
            | NeighborsSetAnnounce(_)
            | CaptureState
            | CaptureInterfaces => false,
        }
    }
}

/// A successful answer to a [`Request`]. Each request has exactly one reply variant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "reply", content = "data")]
pub enum Reply {
    #[serde(rename = "service.status")]
    ServiceStatus(service::StatusReply),
    #[serde(rename = "service.servers")]
    RunningServers(service::RunningServersReply),
    #[serde(rename = "ip_config.adapters")]
    IpConfigAdapters(ip_config::AdaptersReply),
    /// The adapters after the change.
    #[serde(rename = "ip_config.apply")]
    IpConfigApplied(ip_config::AdaptersReply),
    /// The adapters after the renewal.
    #[serde(rename = "ip_config.renew")]
    IpConfigRenewed(ip_config::AdaptersReply),
    #[serde(rename = "ip_config.check_address")]
    IpConfigAddressChecked(ip_config::CheckAddressReply),
    /// The Presets, after any change the request made.
    #[serde(rename = "ip_config.presets")]
    IpConfigPresets(ip_config::PresetsReply),
    /// Reply to both ping requests: the settings now.
    #[serde(rename = "firewall.ping")]
    FirewallPing(firewall::PingSettings),
    #[serde(rename = "firewall.state")]
    FirewallState(firewall::FirewallState),
    /// Reply to `syslog.state`, `start`, `stop` and `set_saving`: the state now.
    #[serde(rename = "syslog.state")]
    SyslogState(syslog::SyslogState),
    #[serde(rename = "syslog.messages")]
    SyslogMessages(syslog::MessagesReply),
    /// Reply to the DHCP requests but `dhcp.leases`: the state now.
    #[serde(rename = "dhcp.state")]
    DhcpState(dhcp::DhcpState),
    #[serde(rename = "dhcp.leases")]
    DhcpLeases(dhcp::LeasesReply),
    /// Reply to every TFTP request: the state now.
    #[serde(rename = "tftp.state")]
    TftpState(tftp::TftpState),
    /// Reply to every scanner request: the state now.
    #[serde(rename = "scanner.state")]
    ScannerState(scanner::ScanState),
    /// Reply to every ping request: the targets now.
    #[serde(rename = "ping.state")]
    PingState(ping::PingState),
    /// Reply to every trace request: the trace now.
    #[serde(rename = "trace.state")]
    TraceState(ping::TraceState),
    /// Reply to every Wake-on-LAN request: the saved devices now.
    #[serde(rename = "wol.state")]
    WolState(wol::WolState),
    /// Reply to every Port Check request: the check now.
    #[serde(rename = "ports.state")]
    PortsState(ports::PortCheckState),
    #[serde(rename = "ports.listening")]
    PortsListening(ports::ListeningReply),

    #[serde(rename = "dns.lookup")]
    DnsLookup(dns::LookupReply),

    #[serde(rename = "traffic.state")]
    TrafficState(traffic::TrafficState),
    #[serde(rename = "traffic.public_ip")]
    TrafficPublicIp(traffic::PublicIpReply),

    #[serde(rename = "wifi.state")]
    WifiState(wifi::WifiState),
    #[serde(rename = "wifi.password")]
    WifiPassword(wifi::PasswordReply),

    #[serde(rename = "hosts.state")]
    HostsState(hosts::HostsState),
    #[serde(rename = "hosts.saved")]
    HostsSaved(hosts::SaveReply),

    #[serde(rename = "speed.state")]
    SpeedState(speed::SpeedState),

    #[serde(rename = "sharing.state")]
    SharingState(sharing::SharingState),

    #[serde(rename = "neighbors.state")]
    NeighborsState(neighbors::NeighborsState),

    #[serde(rename = "capture.state")]
    CaptureState(capture::CaptureState),
    #[serde(rename = "capture.interfaces")]
    CaptureInterfaces(capture::InterfacesReply),
    #[serde(rename = "capture.packets")]
    CapturePackets(capture::PacketsReply),
    #[serde(rename = "capture.packet")]
    CapturePacket(capture::PacketReply),
    #[serde(rename = "capture.saved")]
    CaptureSaved(capture::SaveReply),
    #[serde(rename = "capture.follow")]
    CaptureFollow(capture::FollowReply),
    #[serde(rename = "capture.statistics")]
    CaptureStatistics(capture::StatisticsReply),

    #[serde(rename = "routing.state")]
    RoutingState(routing::RoutingState),
    #[serde(rename = "firewall.rules")]
    FirewallRules(firewall::RulesReply),

    #[serde(rename = "quick.fixed")]
    QuickFixed(quick::FixReply),
}

/// Something the service tells every connected app without being asked.
///
/// The wire name (`event`) is `<area>.<what-happened>`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", content = "data")]
pub enum Event {
    #[serde(rename = "service.stopping")]
    ServiceStopping,
    /// A server started or stopped.
    #[serde(rename = "server.changed")]
    ServerChanged(service::ServerChange),
    /// An adapter changed (link, speed, address, DNS), or one was added or
    /// removed. Carries every adapter as they are now.
    #[serde(rename = "ip_config.adapters_changed")]
    IpConfigAdaptersChanged(ip_config::AdaptersReply),
    /// A Preset was saved, renamed or deleted. Carries every Preset.
    #[serde(rename = "ip_config.presets_changed")]
    IpConfigPresetsChanged(ip_config::PresetsReply),
    /// Ping was allowed or blocked, or its profiles changed.
    #[serde(rename = "firewall.ping_changed")]
    FirewallPingChanged(firewall::PingSettings),

    /// A Quick Actions firewall switch or opened port changed.
    #[serde(rename = "firewall.changed")]
    FirewallChanged(firewall::FirewallState),
    /// The syslog receiver started, stopped or moved.
    #[serde(rename = "syslog.changed")]
    SyslogChanged(syslog::SyslogState),
    /// A syslog message arrived.
    #[serde(rename = "syslog.message")]
    SyslogMessage(syslog::SyslogMessage),
    /// The DHCP Server started, stopped, reloaded or granted or ended a
    /// lease.
    #[serde(rename = "dhcp.changed")]
    DhcpChanged(dhcp::DhcpState),
    /// The TFTP Server started, stopped or its settings changed.
    #[serde(rename = "tftp.changed")]
    TftpChanged(tftp::TftpState),
    /// A transfer started, progressed or ended.
    #[serde(rename = "tftp.transfer")]
    TftpTransfer(tftp::Transfer),
    /// A scan started, stopped or finished.
    #[serde(rename = "scanner.changed")]
    ScannerChanged(scanner::ScanState),
    /// A scan found a device.
    #[serde(rename = "scanner.found")]
    ScannerFound(scanner::Device),
    /// A scan checked more addresses (a few times a second at most).
    #[serde(rename = "scanner.progress")]
    ScannerProgress(scanner::ScanProgress),
    /// A target was added or removed, the interval changed, or pinging was
    /// stopped or started.
    #[serde(rename = "ping.changed")]
    PingChanged(ping::PingState),
    /// A target was pinged: how it stands now.
    #[serde(rename = "ping.result")]
    PingResult(ping::PingTarget),
    /// A trace started, found a hop or its name, or ended.
    #[serde(rename = "trace.changed")]
    TraceChanged(ping::TraceState),
    /// A device was saved, removed or woken.
    #[serde(rename = "wol.changed")]
    WolChanged(wol::WolState),
    /// A port check started, checked a port, or ended.
    #[serde(rename = "ports.changed")]
    PortsChanged(ports::PortCheckState),

    /// Every adapter's speeds and totals, every second.
    #[serde(rename = "traffic.sample")]
    TrafficSample(traffic::TrafficSample),
    /// The Wi-Fi connection or the networks around changed.
    #[serde(rename = "wifi.changed")]
    WifiChanged(wifi::WifiState),
    /// A Speed Test started, measured a second, or ended.
    #[serde(rename = "speed.changed")]
    SpeedChanged(speed::SpeedState),
    /// Internet Sharing was turned on or off.
    #[serde(rename = "sharing.changed")]
    SharingChanged(sharing::SharingState),
    /// A neighbor was heard or expired, or listening started or stopped.
    #[serde(rename = "neighbors.changed")]
    NeighborsChanged(neighbors::NeighborsState),
    /// A capture started, got packets (a few times a second at most) or
    /// ended. The packets themselves have to be asked for: only accounts
    /// that may capture get to see them.
    #[serde(rename = "capture.changed")]
    CaptureChanged(capture::CaptureState),
}

/// Why a request could not be carried out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorReply {
    /// Stable, machine-readable reason, e.g. `bad_request`. The app maps it to
    /// text from its catalogue.
    pub code: String,
    /// Detail for the log. Not shown to the user as is.
    pub detail: String,
}

/// A request with the id the reply will carry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RequestEnvelope {
    pub id: u64,
    #[serde(flatten)]
    pub request: Request,
}

/// The answer to the request with the same id.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplyEnvelope {
    pub id: u64,
    pub result: Result<Reply, ErrorReply>,
}

/// Every line the service writes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "body", rename_all = "snake_case")]
pub enum ServiceMessage {
    Reply(ReplyEnvelope),
    Event(Event),
}

/// Encodes one message as a single line, newline included.
pub fn encode_line<T: Serialize>(message: &T) -> String {
    let mut line = serde_json::to_string(message).expect("protocol types always serialize");
    line.push('\n');
    line
}

/// Decodes one line (with or without its trailing newline).
pub fn decode_line<T: for<'de> Deserialize<'de>>(line: &str) -> Result<T, serde_json::Error> {
    serde_json::from_str(line.trim_end())
}
