//! Seam 1: who may have the service change the PC (ADR 0005), through the
//! service request interface against the fake host.

use std::sync::Arc;

use matools_host::fake::FakeHost;
use matools_host::{Rights, User};
use matools_protocol::firewall::{GroupSwitch, RuleGroup};
use matools_protocol::service::Permission;
use matools_protocol::{Reply, Request};
use matools_service::{Caller, Service};

const STANDARD: &str = "S-1-5-21-1-2-3-1001";

fn standard_user(host: &FakeHost, rights: Rights) -> Caller {
    host.set_rights(STANDARD, rights);
    Caller::User(User::named(STANDARD))
}

async fn permission(service: &Service, caller: &Caller) -> Permission {
    match service.handle_from(caller, Request::ServiceStatus).await {
        Ok(Reply::ServiceStatus(status)) => status.permission,
        other => panic!("expected a status reply, got {other:?}"),
    }
}

/// A change: turns on Remote Desktop's firewall rules.
fn allow_remote_desktop() -> Request {
    Request::FirewallSetGroup(GroupSwitch {
        group: RuleGroup::RemoteDesktop,
        enabled: true,
    })
}

#[tokio::test]
async fn an_administrator_may_change_the_pc_without_elevating() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());
    let caller = standard_user(&host, Rights::Administrator);

    assert_eq!(
        permission(&service, &caller).await,
        Permission::Administrator
    );
    assert!(
        service
            .handle_from(&caller, allow_remote_desktop())
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn an_account_an_administrator_approved_may_change_the_pc() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());
    let caller = standard_user(&host, Rights::Approved);

    assert_eq!(permission(&service, &caller).await, Permission::Approved);
    assert!(
        service
            .handle_from(&caller, allow_remote_desktop())
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn a_standard_account_is_refused_changes_until_approved() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());
    let caller = standard_user(&host, Rights::ReadOnly);

    assert_eq!(permission(&service, &caller).await, Permission::NotApproved);
    let refused = service
        .handle_from(&caller, allow_remote_desktop())
        .await
        .unwrap_err();
    assert_eq!(refused.code, "needs_approval");
    assert!(
        host.recorded_rule_group_changes().is_empty(),
        "the firewall was not touched"
    );

    host.set_rights(STANDARD, Rights::Approved);
    assert!(
        service
            .handle_from(&caller, allow_remote_desktop())
            .await
            .is_ok(),
        "an approval counts at once"
    );
}

#[tokio::test]
async fn a_standard_account_may_still_use_the_tools_that_only_read() {
    let host = Arc::new(FakeHost::new());
    let service = Service::new(host.clone());
    let caller = standard_user(&host, Rights::ReadOnly);

    for request in [
        Request::IpConfigAdapters,
        Request::FirewallPing,
        Request::PingState,
        Request::ScannerState,
        Request::WifiState,
    ] {
        let method = request.method();
        assert!(
            service.handle_from(&caller, request).await.is_ok(),
            "{method} is open to every account"
        );
    }
}

#[tokio::test]
async fn an_app_whose_account_is_unknown_may_not_change_the_pc() {
    let service = Service::new(Arc::new(FakeHost::new()));

    assert_eq!(
        permission(&service, &Caller::Unknown).await,
        Permission::NotApproved
    );
    let refused = service
        .handle_from(&Caller::Unknown, allow_remote_desktop())
        .await
        .unwrap_err();
    assert_eq!(refused.code, "needs_approval");
}

#[tokio::test]
async fn the_service_itself_may_change_the_pc() {
    let service = Service::new(Arc::new(FakeHost::new()));

    assert_eq!(
        permission(&service, &Caller::Service).await,
        Permission::Administrator
    );
    assert!(service.handle(allow_remote_desktop()).await.is_ok());
}
