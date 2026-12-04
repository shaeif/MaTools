//! Speed Test: iperf3 tests from this PC to a server. Mirrored by
//! `app/src/widgets/speed/speed.ts`.

use serde::{Deserialize, Serialize};

/// iperf3's usual port.
pub const DEFAULT_PORT: u16 = 5201;
pub const MAX_SECONDS: u32 = 3600;
pub const MAX_STREAMS: u32 = 128;
/// Tests from other PCs kept for the widget.
pub const KEPT_SERVER_TESTS: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    Tcp,
    Udp,
}

/// `speed.run`: a test to an iperf3 server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestRequest {
    /// Address or host name.
    pub server: String,
    pub port: u16,
    pub protocol: Protocol,
    pub seconds: u32,
    /// Parallel streams.
    pub streams: u32,
    /// The server sends to this PC instead.
    pub reverse: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TestStatus {
    Connecting,
    Running,
    Done,
    Failed,
    Stopped,
}

/// The latest test, while it runs and after.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Test {
    pub request: TestRequest,
    pub status: TestStatus,
    /// Bits per second, one per second of the test so far.
    pub per_second: Vec<f64>,
    /// Once done: what arrived, per second on average.
    pub average_bps: Option<f64>,
    pub sent_bytes: Option<u64>,
    /// TCP: data sent again.
    pub retransmits: Option<u64>,
    /// UDP: datagrams lost, in percent.
    pub lost_percent: Option<f64>,
    pub jitter_ms: Option<f64>,
    /// Why it failed, in iperf3's words.
    pub error: Option<String>,
}

/// A test another PC ran against this PC's iperf3 server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServerTest {
    /// The other PC's address, as iperf3 gives it.
    pub from: String,
    /// When it began, in milliseconds since 1970.
    pub at_ms: u64,
    pub protocol: Protocol,
    pub seconds: u32,
    /// This PC sent (the other PC used `-R`).
    pub reverse: bool,
    pub bits_per_second: f64,
}

/// This PC as an iperf3 server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServerState {
    pub running: bool,
    /// The port it serves (or last served) on.
    pub port: u16,
    /// Newest first, at most [`KEPT_SERVER_TESTS`].
    pub tests: Vec<ServerTest>,
    /// Why the server stopped by itself, in iperf3's words.
    pub error: Option<String>,
}

/// `speed.server_start`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerStartRequest {
    pub port: u16,
}

/// Reply to the `speed.*` requests, and the [`crate::Event::SpeedChanged`]
/// event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpeedState {
    pub test: Option<Test>,
    pub server: ServerState,
}
