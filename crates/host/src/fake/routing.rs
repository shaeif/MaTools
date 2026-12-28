use std::io;

use super::FakeHost;
use crate::Routing;
use crate::routing::{Route, RouteChange, RouteKey, RoutingInterface};

/// The fake's route table and what was done to it.
#[derive(Debug, Default)]
pub(super) struct Table {
    routes: Vec<Route>,
    interfaces: Vec<RoutingInterface>,
    changes: Vec<Vec<RouteChange>>,
}

impl Table {
    fn find(&mut self, key: &RouteKey) -> io::Result<usize> {
        self.routes
            .iter()
            .position(|route| route.key == *key)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such route"))
    }
}

impl Routing for FakeHost {
    fn routes(&self) -> io::Result<Vec<Route>> {
        self.fails("routes")?;
        Ok(self.state().routing.routes.clone())
    }

    fn routing_interfaces(&self) -> io::Result<Vec<RoutingInterface>> {
        Ok(self.state().routing.interfaces.clone())
    }

    fn change_routes(&self, changes: &[RouteChange]) -> io::Result<()> {
        self.fails("change_routes")?;
        let mut state = self.state();
        let table = &mut state.routing;
        table.changes.push(changes.to_vec());
        for change in changes {
            match change {
                RouteChange::Add {
                    key,
                    metric,
                    persistent,
                } => table.routes.push(Route {
                    key: key.clone(),
                    metric: *metric,
                    manual: true,
                    persistent: *persistent,
                }),
                RouteChange::Remove { key, .. } => {
                    let at = table.find(key)?;
                    table.routes.remove(at);
                }
                RouteChange::SetMetric { key, metric, .. } => {
                    let at = table.find(key)?;
                    table.routes[at].metric = *metric;
                }
            }
        }
        Ok(())
    }

    fn set_routing_interface(
        &self,
        interface: u32,
        forwarding: bool,
        metric: Option<u32>,
    ) -> io::Result<()> {
        self.fails("set_routing_interface")?;
        let mut state = self.state();
        let found = state
            .routing
            .interfaces
            .iter_mut()
            .find(|i| i.interface == interface)
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        found.forwarding = forwarding;
        found.automatic_metric = metric.is_none();
        if let Some(metric) = metric {
            found.metric = metric;
        }
        Ok(())
    }
}

impl FakeHost {
    pub fn set_routing(&self, interfaces: Vec<RoutingInterface>, routes: Vec<Route>) {
        let mut state = self.state();
        state.routing.interfaces = interfaces;
        state.routing.routes = routes;
    }

    /// Each `change_routes` call, in order: one prompt each, where Windows
    /// asks.
    pub fn recorded_route_changes(&self) -> Vec<Vec<RouteChange>> {
        self.state().routing.changes.clone()
    }
}
