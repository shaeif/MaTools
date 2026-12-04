//! Seam 1: IP Config Presets through the service request interface, against
//! the fake host.

use std::net::Ipv4Addr;
use std::sync::Arc;

use matools_host::fake::FakeHost;
use matools_protocol::ip_config::{
    AddressSettings, DeletePresetRequest, Preset, PresetsReply, RenamePresetRequest,
    SavePresetRequest,
};
use matools_protocol::{ErrorReply, Event, Reply, Request};
use matools_service::Service;

fn office() -> SavePresetRequest {
    SavePresetRequest {
        name: "Office".into(),
        address: AddressSettings::Static {
            address: Ipv4Addr::new(192, 168, 10, 50),
            prefix: 24,
            gateway: Some(Ipv4Addr::new(192, 168, 10, 1)),
        },
        dns: Some(vec![
            Ipv4Addr::new(192, 168, 10, 2),
            Ipv4Addr::new(1, 1, 1, 1),
        ]),
    }
}

fn home() -> SavePresetRequest {
    SavePresetRequest {
        name: "Home".into(),
        address: AddressSettings::Dhcp,
        dns: None,
    }
}

async fn presets(service: &Service, request: Request) -> Result<Vec<Preset>, ErrorReply> {
    match service.handle(request).await? {
        Reply::IpConfigPresets(PresetsReply { presets }) => Ok(presets),
        other => panic!("expected presets, got {other:?}"),
    }
}

fn names(presets: &[Preset]) -> Vec<&str> {
    presets.iter().map(|p| p.name.as_str()).collect()
}

#[tokio::test]
async fn there_are_no_presets_at_first() {
    let service = Service::new(Arc::new(FakeHost::new()));

    let list = presets(&service, Request::IpConfigPresets).await.unwrap();

    assert!(list.is_empty());
}

#[tokio::test]
async fn saves_the_current_settings_as_a_named_preset() {
    let service = Service::new(Arc::new(FakeHost::new()));
    let mut events = service.subscribe();

    let list = presets(&service, Request::IpConfigSavePreset(office()))
        .await
        .unwrap();

    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "Office");
    assert_eq!(list[0].address, office().address);
    assert_eq!(list[0].dns, office().dns);
    let Ok(Event::IpConfigPresetsChanged(PresetsReply { presets })) = events.try_recv() else {
        panic!("expected presets changed");
    };
    assert_eq!(presets, list);
}

#[tokio::test]
async fn presets_survive_a_restart() {
    let host = Arc::new(FakeHost::new());
    let first = Service::new(host.clone());
    presets(&first, Request::IpConfigSavePreset(office()))
        .await
        .unwrap();
    presets(&first, Request::IpConfigSavePreset(home()))
        .await
        .unwrap();
    drop(first);

    let restarted = Service::new(host);
    let list = presets(&restarted, Request::IpConfigPresets).await.unwrap();

    assert_eq!(names(&list), ["Office", "Home"]);
    assert_eq!(list[1].address, AddressSettings::Dhcp);
}

#[tokio::test]
async fn renames_and_deletes_presets() {
    let service = Service::new(Arc::new(FakeHost::new()));
    presets(&service, Request::IpConfigSavePreset(office()))
        .await
        .unwrap();
    let list = presets(&service, Request::IpConfigSavePreset(home()))
        .await
        .unwrap();
    let (office_id, home_id) = (list[0].id.clone(), list[1].id.clone());

    let renamed = presets(
        &service,
        Request::IpConfigRenamePreset(RenamePresetRequest {
            id: office_id.clone(),
            name: "Head office".into(),
        }),
    )
    .await
    .unwrap();
    let deleted = presets(
        &service,
        Request::IpConfigDeletePreset(DeletePresetRequest { id: home_id }),
    )
    .await
    .unwrap();

    assert_eq!(names(&renamed), ["Head office", "Home"]);
    assert_eq!(names(&deleted), ["Head office"]);
    assert_eq!(deleted[0].id, office_id, "renaming keeps the id");
}

#[tokio::test]
async fn refuses_names_that_are_empty_or_taken() {
    let service = Service::new(Arc::new(FakeHost::new()));
    presets(&service, Request::IpConfigSavePreset(office()))
        .await
        .unwrap();

    let blank = presets(
        &service,
        Request::IpConfigSavePreset(SavePresetRequest {
            name: "  ".into(),
            ..home()
        }),
    )
    .await;
    let taken = presets(
        &service,
        Request::IpConfigSavePreset(SavePresetRequest {
            name: "office".into(),
            ..home()
        }),
    )
    .await;

    assert_eq!(blank.unwrap_err().code, "invalid_name");
    assert_eq!(taken.unwrap_err().code, "name_taken");
}

#[tokio::test]
async fn refuses_settings_that_cannot_work() {
    let service = Service::new(Arc::new(FakeHost::new()));

    let reply = presets(
        &service,
        Request::IpConfigSavePreset(SavePresetRequest {
            name: "Broken".into(),
            address: AddressSettings::Static {
                address: Ipv4Addr::new(192, 168, 1, 5),
                prefix: 24,
                gateway: Some(Ipv4Addr::new(10, 0, 0, 1)),
            },
            dns: Some(vec![]),
        }),
    )
    .await;

    assert_eq!(reply.unwrap_err().code, "invalid_settings");
}

#[tokio::test]
async fn says_when_a_preset_is_gone() {
    let service = Service::new(Arc::new(FakeHost::new()));

    let reply = presets(
        &service,
        Request::IpConfigDeletePreset(DeletePresetRequest { id: "p9".into() }),
    )
    .await;

    assert_eq!(reply.unwrap_err().code, "preset_not_found");
}
