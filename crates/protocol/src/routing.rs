//! The Routing tool: this PC's IPv4 routes, forwarding between adapters
//! (mirrored by `app/src/widgets/routing/routing.ts`).

use std::net::Ipv4Addr;

use serde::{Deserialize, Serialize};

/// A route as the user sets it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteSettings {
    pub destination: Ipv4Addr,
    pub prefix: u8,
    /// The next router; `None` for a network on the adapter's own link.
    pub gateway: Option<Ipv4Addr>,
    /// The adapter's number, as in [`RoutingInterface::interface`].
    pub interface: u32,
    /// The route's own metric; Windows adds the adapter's to it.
    pub metric: u32,
    /// Comes back after a restart.
    pub persistent: bool,
}

/// Where a route comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteKind {
    /// Added by a person, or the gateway of a fixed address.
    Manual,
    /// The gateway the DHCP server gave; comes back with the next lease.
    Dhcp,
    /// Windows' own, for the PC's addresses and networks. Can't be changed.
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Route {
    #[serde(flatten)]
    pub settings: RouteSettings,
    pub kind: RouteKind,
}

/// How an adapter takes part in routing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutingInterface {
    pub interface: u32,
    /// The adapter's id, as in [`crate::ip_config::Adapter::id`]; `None`
    /// for loopback and the like, which can't be changed.
    pub adapter_id: Option<String>,
    pub name: String,
    pub connected: bool,
    /// Packets that arrive here for other networks are passed on.
    pub forwarding: bool,
    pub metric: u32,
    /// Windows chooses the metric.
    pub automatic_metric: bool,
}

/// Reply to every `routing.*` request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutingState {
    /// By destination, the most specific last; then by total metric.
    pub routes: Vec<Route>,
    pub interfaces: Vec<RoutingInterface>,
}

/// Makes the route `from` the route `to`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateRouteRequest {
    pub from: RouteSettings,
    pub to: RouteSettings,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetInterfaceRequest {
    pub interface: u32,
    pub forwarding: bool,
    /// `None`: Windows chooses.
    pub metric: Option<u32>,
}

/// The highest metric Windows takes.
pub const MAX_METRIC: u32 = 9999;
