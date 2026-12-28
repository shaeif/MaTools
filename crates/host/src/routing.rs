//! The PC's IPv4 routes, and forwarding between its adapters.

use std::io;
use std::net::Ipv4Addr;

/// Where a route leads: what identifies it, on one adapter.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RouteKey {
    pub destination: Ipv4Addr,
    pub prefix: u8,
    /// The next router; `None` for a network on the adapter's own link.
    pub gateway: Option<Ipv4Addr>,
    /// The adapter's number in Windows (it also numbers loopback, which is
    /// not one of [`crate::Adapters::adapters`]).
    pub interface: u32,
}

/// One line of Windows' IPv4 route table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    pub key: RouteKey,
    /// The route's own metric; Windows adds the adapter's to it.
    pub metric: u32,
    /// Added by a person (or as an adapter's fixed gateway), so it can be
    /// changed; the others come from Windows and from DHCP.
    pub manual: bool,
    /// Comes back after a restart.
    pub persistent: bool,
}

/// How an adapter takes part in routing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutingInterface {
    pub interface: u32,
    /// The adapter's id, as in [`crate::adapters::Adapter::id`].
    pub adapter_id: Option<String>,
    pub name: String,
    pub connected: bool,
    /// Packets that arrive here for other networks are passed on.
    pub forwarding: bool,
    /// Added to the metric of every route on the adapter.
    pub metric: u32,
    /// Windows chooses the metric by the link's speed.
    pub automatic_metric: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouteChange {
    Add {
        key: RouteKey,
        metric: u32,
        persistent: bool,
    },
    Remove {
        key: RouteKey,
        persistent: bool,
    },
    SetMetric {
        key: RouteKey,
        metric: u32,
        persistent: bool,
    },
}

/// Routing calls block: call them off the async runtime. Changes need
/// administrator rights.
pub trait Routing {
    fn routes(&self) -> io::Result<Vec<Route>>;

    /// Every IPv4 interface, loopback included.
    fn routing_interfaces(&self) -> io::Result<Vec<RoutingInterface>>;

    /// Carries out the changes in order, stopping at the first that fails.
    fn change_routes(&self, changes: &[RouteChange]) -> io::Result<()>;

    /// Turns forwarding on or off for an adapter and sets its metric
    /// (`None`: Windows chooses).
    fn set_routing_interface(
        &self,
        interface: u32,
        forwarding: bool,
        metric: Option<u32>,
    ) -> io::Result<()>;
}
