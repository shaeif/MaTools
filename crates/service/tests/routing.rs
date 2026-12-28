//! Seam 1: the Routing tool's routes and forwarding through the service
//! request interface, against the fake host's route table.

use std::net::Ipv4Addr;
use std::sync::Arc;

use matools_host::adapters::{Adapter as HostAdapter, Ipv4Interface, LinkStatus};
use matools_host::fake::FakeHost;
use matools_host::routing::{Route, RouteChange, RouteKey, RoutingInterface};
use matools_protocol::routing::{
    RouteKind, RouteSettings, RoutingState, SetInterfaceRequest, UpdateRouteRequest,
};
use matools_protocol::{ErrorReply, Reply, Request};
use matools_service::Service;

const WIFI: u32 = 16;
const LAB: u32 = 7;
const LOOPBACK: u32 = 1;
const GATEWAY: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 1);
const LAB_ROUTER: Ipv4Addr = Ipv4Addr::new(10, 0, 50, 254);

fn adapter(
    id: &str,
    name: &str,
    dhcp: bool,
    address: [u8; 4],
    gateway: Option<Ipv4Addr>,
) -> HostAdapter {
    HostAdapter {
        id: id.into(),
        name: name.into(),
        description: String::new(),
        status: LinkStatus::Up,
        speed_bps: None,
        mac: None,
        dhcp,
        addresses: vec![Ipv4Interface {
            address: address.into(),
            prefix: 24,
        }],
        gateway,
        dns: vec![],
        dns_automatic: dhcp,
    }
}

fn interface(index: u32, id: Option<&str>, name: &str) -> RoutingInterface {
    RoutingInterface {
        interface: index,
        adapter_id: id.map(Into::into),
        name: name.into(),
        connected: true,
        forwarding: false,
        metric: 25,
        automatic_metric: true,
    }
}

fn route(to: [u8; 4], prefix: u8, gateway: Option<Ipv4Addr>, index: u32, manual: bool) -> Route {
    Route {
        key: RouteKey {
            destination: to.into(),
            prefix,
            gateway,
            interface: index,
        },
        metric: 0,
        manual,
        persistent: false,
    }
}

fn setup() -> (Arc<FakeHost>, Arc<Service>) {
    let host = Arc::new(FakeHost::new());
    host.set_adapters(vec![
        adapter("{WIFI}", "Wi-Fi", true, [192, 168, 1, 23], Some(GATEWAY)),
        adapter("{LAB}", "Lab", false, [10, 0, 50, 1], None),
    ]);
    host.set_routing(
        vec![
            interface(LOOPBACK, None, "Loopback"),
            interface(WIFI, Some("{WIFI}"), "Wi-Fi"),
            interface(LAB, Some("{LAB}"), "Lab"),
        ],
        vec![
            route([224, 0, 0, 0], 4, None, LAB, true),
            route([10, 0, 50, 0], 24, None, LAB, false),
            route([192, 168, 1, 0], 24, None, WIFI, false),
            route([0, 0, 0, 0], 0, Some(GATEWAY), WIFI, true),
        ],
    );
    let service = Service::new(host.clone());
    (host, service)
}

async fn ask(service: &Service, request: Request) -> Result<RoutingState, ErrorReply> {
    match service.handle(request).await? {
        Reply::RoutingState(state) => Ok(state),
        other => panic!("expected the routing state, got {other:?}"),
    }
}

fn office() -> RouteSettings {
    RouteSettings {
        destination: Ipv4Addr::new(172, 16, 0, 0),
        prefix: 12,
        gateway: Some(LAB_ROUTER),
        interface: LAB,
        metric: 5,
        persistent: true,
    }
}

async fn refused(service: &Service, request: Request) -> String {
    ask(service, request).await.unwrap_err().code
}

#[tokio::test]
async fn shows_every_route_and_who_it_comes_from() {
    let (_, service) = setup();

    let state = ask(&service, Request::RoutingState).await.unwrap();

    let kinds: Vec<_> = state
        .routes
        .iter()
        .map(|r| (r.settings.destination.octets()[0], r.kind))
        .collect();
    assert_eq!(
        kinds,
        [
            (0, RouteKind::Dhcp),
            (10, RouteKind::System),
            (192, RouteKind::System),
            (224, RouteKind::System),
        ]
    );
    assert_eq!(state.interfaces.len(), 3);
}

#[tokio::test]
async fn adds_changes_and_removes_a_route() {
    let (host, service) = setup();

    let state = ask(&service, Request::RoutingAdd(office())).await.unwrap();
    assert!(
        state
            .routes
            .iter()
            .any(|r| r.settings == office() && r.kind == RouteKind::Manual)
    );

    let cheaper = RouteSettings {
        metric: 1,
        ..office()
    };
    let update = Request::RoutingUpdate(UpdateRouteRequest {
        from: office(),
        to: cheaper.clone(),
    });
    let state = ask(&service, update).await.unwrap();
    assert!(state.routes.iter().any(|r| r.settings == cheaper));

    let state = ask(&service, Request::RoutingRemove(cheaper))
        .await
        .unwrap();
    assert_eq!(state.routes.len(), 4);
    assert_eq!(host.recorded_route_changes().len(), 3, "one prompt each");
}

#[tokio::test]
async fn a_moved_route_is_added_before_the_old_one_goes() {
    let (host, service) = setup();
    ask(&service, Request::RoutingAdd(office())).await.unwrap();
    let to = RouteSettings {
        gateway: Some(Ipv4Addr::new(10, 0, 50, 253)),
        ..office()
    };

    let update = Request::RoutingUpdate(UpdateRouteRequest { from: office(), to });
    ask(&service, update).await.unwrap();

    let changes = host.recorded_route_changes();
    assert!(matches!(
        changes.last().unwrap()[..],
        [RouteChange::Add { .. }, RouteChange::Remove { .. }]
    ));
}

#[tokio::test]
async fn refuses_routes_windows_would_drop_traffic_on() {
    let (host, service) = setup();
    let add = |change: fn(&mut RouteSettings)| {
        let mut route = office();
        change(&mut route);
        Request::RoutingAdd(route)
    };

    for (code, request) in [
        (
            "invalid_route",
            add(|r| r.destination = Ipv4Addr::new(172, 16, 0, 9)),
        ),
        ("invalid_route", add(|r| r.prefix = 33)),
        ("invalid_route", add(|r| r.metric = 10_000)),
        (
            "invalid_route",
            add(|r| (r.destination, r.prefix) = (Ipv4Addr::new(127, 0, 0, 0), 8)),
        ),
        (
            "invalid_route",
            add(|r| (r.destination, r.prefix, r.gateway) = (Ipv4Addr::UNSPECIFIED, 0, None)),
        ),
        ("gateway_unreachable", add(|r| r.gateway = Some(GATEWAY))),
        ("adapter_not_found", add(|r| r.interface = LOOPBACK)),
    ] {
        assert_eq!(refused(&service, request).await, code);
    }
    assert!(host.recorded_route_changes().is_empty(), "nobody was asked");
}

#[tokio::test]
async fn windows_own_routes_and_doubles_are_refused() {
    let (_, service) = setup();
    let own = RouteSettings {
        destination: Ipv4Addr::new(10, 0, 50, 0),
        prefix: 24,
        gateway: None,
        interface: LAB,
        metric: 0,
        persistent: false,
    };

    assert_eq!(
        refused(&service, Request::RoutingRemove(own.clone())).await,
        "route_protected"
    );
    assert_eq!(
        refused(&service, Request::RoutingAdd(own)).await,
        "route_exists"
    );
    assert_eq!(
        refused(&service, Request::RoutingRemove(office())).await,
        "route_not_found"
    );
}

#[tokio::test]
async fn forwarding_and_the_metric_are_set_for_each_adapter() {
    let (_, service) = setup();
    let set = |interface, metric| {
        Request::RoutingSetInterface(SetInterfaceRequest {
            interface,
            forwarding: true,
            metric,
        })
    };

    let state = ask(&service, set(LAB, Some(10))).await.unwrap();
    let lab = state
        .interfaces
        .iter()
        .find(|i| i.interface == LAB)
        .unwrap();
    assert!(lab.forwarding && !lab.automatic_metric);
    assert_eq!(lab.metric, 10);
    let wifi = state
        .interfaces
        .iter()
        .find(|i| i.interface == WIFI)
        .unwrap();
    assert!(!wifi.forwarding);

    let state = ask(&service, set(LAB, None)).await.unwrap();
    assert!(
        state
            .interfaces
            .iter()
            .any(|i| i.interface == LAB && i.automatic_metric)
    );
    assert_eq!(
        refused(&service, set(LOOPBACK, None)).await,
        "adapter_not_found"
    );
    assert_eq!(refused(&service, set(LAB, Some(0))).await, "invalid_route");
}
