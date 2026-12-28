//! Routing: shows the PC's IPv4 routes and changes the ones a person may
//! change, and turns forwarding on and off for each adapter.

use std::io;
use std::net::Ipv4Addr;

use matools_host::Host;
use matools_host::routing::{Route as HostRoute, RouteChange, RouteKey};
use matools_netlogic::subnet::Subnet;
use matools_protocol::ErrorReply;
use matools_protocol::routing::{
    MAX_METRIC, Route, RouteKind, RouteSettings, RoutingInterface, RoutingState,
    SetInterfaceRequest, UpdateRouteRequest,
};

use super::ip_config::blocking;
use crate::Service;

pub(crate) async fn state(service: &Service) -> Result<RoutingState, ErrorReply> {
    let host = service.host_handle();
    blocking(move || read(host.as_ref()))
        .await
        .map_err(|error| ErrorReply {
            code: "routes_unavailable".into(),
            detail: error.to_string(),
        })
}

pub(crate) async fn add(
    service: &Service,
    route: RouteSettings,
) -> Result<RoutingState, ErrorReply> {
    let now = state(service).await?;
    check(&now, &route)?;
    if now.routes.iter().any(|r| key(&r.settings) == key(&route)) {
        return Err(exists());
    }
    change(service, vec![adding(&route)]).await
}

pub(crate) async fn update(
    service: &Service,
    request: UpdateRouteRequest,
) -> Result<RoutingState, ErrorReply> {
    let now = state(service).await?;
    let from = changeable(&now, &request.from)?;
    let to = request.to;
    if from == to {
        return Ok(now);
    }
    check(&now, &to)?;
    let changes = if key(&from) != key(&to) {
        if now.routes.iter().any(|r| key(&r.settings) == key(&to)) {
            return Err(exists());
        }
        // Added first: if Windows refuses it, the old route is still there.
        vec![adding(&to), removing(&from)]
    } else if from.persistent != to.persistent {
        vec![removing(&from), adding(&to)]
    } else {
        vec![RouteChange::SetMetric {
            key: key(&to),
            metric: to.metric,
            persistent: to.persistent,
        }]
    };
    change(service, changes).await
}

pub(crate) async fn remove(
    service: &Service,
    route: RouteSettings,
) -> Result<RoutingState, ErrorReply> {
    let route = changeable(&state(service).await?, &route)?;
    change(service, vec![removing(&route)]).await
}

pub(crate) async fn set_interface(
    service: &Service,
    request: SetInterfaceRequest,
) -> Result<RoutingState, ErrorReply> {
    let now = state(service).await?;
    if !now
        .interfaces
        .iter()
        .any(|i| i.interface == request.interface && i.adapter_id.is_some())
    {
        return Err(adapter_not_found(request.interface));
    }
    if request.metric.is_some_and(|m| m == 0 || m > MAX_METRIC) {
        return Err(invalid("a metric is 1 to 9999"));
    }
    let host = service.host_handle();
    let SetInterfaceRequest {
        interface,
        forwarding,
        metric,
    } = request;
    blocking(move || host.set_routing_interface(interface, forwarding, metric))
        .await
        .map_err(failed)?;
    tracing::info!(interface, forwarding, ?metric, "adapter's routing changed");
    state(service).await
}

async fn change(service: &Service, changes: Vec<RouteChange>) -> Result<RoutingState, ErrorReply> {
    let host = service.host_handle();
    let summary = format!("{changes:?}");
    blocking(move || host.change_routes(&changes))
        .await
        .map_err(failed)?;
    tracing::info!(changes = %summary, "routes changed");
    state(service).await
}

fn read(host: &dyn Host) -> io::Result<RoutingState> {
    let interfaces = host.routing_interfaces()?;
    let adapters = host.adapters()?;
    let metric = |route: &HostRoute| {
        interfaces
            .iter()
            .find(|i| i.interface == route.key.interface)
            .map_or(0, |i| i.metric)
            + route.metric
    };
    let mut routes = host.routes()?;
    routes.sort_by_key(|r| (r.key.destination, r.key.prefix, metric(r), r.key.interface));
    let from_dhcp = |route: &HostRoute| {
        let id = interfaces
            .iter()
            .find(|i| i.interface == route.key.interface)
            .and_then(|i| i.adapter_id.as_deref());
        route.key.prefix == 0
            && !route.persistent
            && adapters
                .iter()
                .any(|a| Some(a.id.as_str()) == id && a.dhcp && a.gateway == route.key.gateway)
    };
    Ok(RoutingState {
        routes: routes
            .iter()
            .map(|route| Route {
                kind: if from_dhcp(route) {
                    RouteKind::Dhcp
                } else if route.manual && is_ordinary(route.key.destination, route.key.prefix) {
                    RouteKind::Manual
                } else {
                    RouteKind::System
                },
                settings: RouteSettings {
                    destination: route.key.destination,
                    prefix: route.key.prefix,
                    gateway: route.key.gateway,
                    interface: route.key.interface,
                    metric: route.metric,
                    persistent: route.persistent,
                },
            })
            .collect(),
        interfaces: interfaces
            .into_iter()
            .map(|i| RoutingInterface {
                interface: i.interface,
                adapter_id: i.adapter_id,
                name: i.name,
                connected: i.connected,
                forwarding: i.forwarding,
                metric: i.metric,
                automatic_metric: i.automatic_metric,
            })
            .collect(),
    })
}

/// Not loopback, multicast or broadcast: those are Windows' to route.
fn is_ordinary(destination: Ipv4Addr, prefix: u8) -> bool {
    !(destination.is_loopback()
        || destination.is_multicast()
        || destination.is_broadcast()
        || (destination.is_unspecified() && prefix != 0))
}

/// Whether Windows could have the route, before anyone is asked anything.
fn check(now: &RoutingState, route: &RouteSettings) -> Result<(), ErrorReply> {
    if route.prefix > 32 {
        return Err(invalid("a prefix is 0 to 32"));
    }
    let mask = u32::MAX
        .checked_shl(32 - u32::from(route.prefix))
        .unwrap_or(0);
    if u32::from(route.destination) & !mask != 0 {
        return Err(invalid("the destination is not the start of that network"));
    }
    if !is_ordinary(route.destination, route.prefix) {
        return Err(invalid(
            "Windows keeps the routes to that destination itself",
        ));
    }
    if route.metric > MAX_METRIC {
        return Err(invalid("a metric is 0 to 9999"));
    }
    if !now
        .interfaces
        .iter()
        .any(|i| i.interface == route.interface && i.adapter_id.is_some())
    {
        return Err(adapter_not_found(route.interface));
    }
    let Some(gateway) = route.gateway else {
        if route.prefix == 0 {
            return Err(invalid("a default route needs a gateway"));
        }
        return Ok(());
    };
    if gateway.is_unspecified() || !is_ordinary(gateway, 32) {
        return Err(invalid("the gateway must be a device's address"));
    }
    // Windows takes a gateway it can't reach and then drops the traffic.
    let on_link = now.routes.iter().any(|r| {
        r.settings.interface == route.interface
            && r.settings.gateway.is_none()
            && Subnet {
                address: r.settings.destination,
                prefix: r.settings.prefix,
            }
            .contains(gateway)
    });
    if on_link {
        Ok(())
    } else {
        Err(ErrorReply {
            code: "gateway_unreachable".into(),
            detail: format!("{gateway} is not on a network of that adapter"),
        })
    }
}

/// The route as it is now, if it may be changed.
fn changeable(now: &RoutingState, route: &RouteSettings) -> Result<RouteSettings, ErrorReply> {
    let found = now
        .routes
        .iter()
        .find(|r| key(&r.settings) == key(route))
        .ok_or_else(|| ErrorReply {
            code: "route_not_found".into(),
            detail: "the route is no longer there".into(),
        })?;
    if found.kind == RouteKind::System {
        return Err(ErrorReply {
            code: "route_protected".into(),
            detail: "Windows keeps this route itself".into(),
        });
    }
    Ok(found.settings.clone())
}

fn key(route: &RouteSettings) -> RouteKey {
    RouteKey {
        destination: route.destination,
        prefix: route.prefix,
        gateway: route.gateway,
        interface: route.interface,
    }
}

fn adding(route: &RouteSettings) -> RouteChange {
    RouteChange::Add {
        key: key(route),
        metric: route.metric,
        persistent: route.persistent,
    }
}

fn removing(route: &RouteSettings) -> RouteChange {
    RouteChange::Remove {
        key: key(route),
        persistent: route.persistent,
    }
}

fn invalid(reason: &str) -> ErrorReply {
    ErrorReply {
        code: "invalid_route".into(),
        detail: reason.into(),
    }
}

fn exists() -> ErrorReply {
    ErrorReply {
        code: "route_exists".into(),
        detail: "there is such a route already".into(),
    }
}

fn adapter_not_found(interface: u32) -> ErrorReply {
    ErrorReply {
        code: "adapter_not_found".into(),
        detail: format!("no adapter {interface}"),
    }
}

fn failed(error: io::Error) -> ErrorReply {
    tracing::warn!(%error, "routing could not be changed");
    ErrorReply {
        code: "change_failed".into(),
        detail: error.to_string(),
    }
}
