//! The lines the desktop app's widgets read: their shape is what
//! `app/src/lib/service` expects, so it must not drift.

use matools_protocol::service::{RunningServersReply, Server, ServerChange};
use matools_protocol::{
    Event, Reply, ReplyEnvelope, Request, RequestEnvelope, ServiceMessage, decode_line, encode_line,
};

#[test]
fn asking_for_the_running_servers() {
    let request: RequestEnvelope = decode_line(r#"{"id":7,"method":"service.servers"}"#).unwrap();
    assert_eq!(request.request, Request::RunningServers);

    let reply = ServiceMessage::Reply(ReplyEnvelope {
        id: 7,
        result: Ok(Reply::RunningServers(RunningServersReply {
            running: vec![Server::Dhcp, Server::Neighbors],
        })),
    });
    assert_eq!(
        encode_line(&reply),
        "{\"kind\":\"reply\",\"body\":{\"id\":7,\"result\":{\"Ok\":{\"reply\":\"service.servers\",\"data\":{\"running\":[\"dhcp\",\"neighbors\"]}}}}}\n"
    );
}

#[test]
fn a_server_starting_or_stopping() {
    let event = ServiceMessage::Event(Event::ServerChanged(ServerChange {
        server: Server::Syslog,
        running: false,
    }));
    assert_eq!(
        encode_line(&event),
        "{\"kind\":\"event\",\"body\":{\"event\":\"server.changed\",\"data\":{\"server\":\"syslog\",\"running\":false}}}\n"
    );
}

#[test]
fn the_adapters_and_their_changes() {
    use matools_protocol::ip_config::{Adapter, AdaptersReply, Ipv4Interface};
    use std::net::Ipv4Addr;

    let request: RequestEnvelope =
        decode_line(r#"{"id":3,"method":"ip_config.adapters"}"#).unwrap();
    assert_eq!(request.request, matools_protocol::Request::IpConfigAdapters);

    let adapters = AdaptersReply {
        adapters: vec![Adapter {
            id: "{A}".into(),
            name: "Wi-Fi".into(),
            description: "Intel(R) Wi-Fi 6 AX201".into(),
            connected: true,
            speed_bps: Some(866_000_000),
            mac: Some("50-E0-85-49-03-50".into()),
            dhcp: true,
            addresses: vec![Ipv4Interface {
                address: Ipv4Addr::new(192, 168, 18, 7),
                prefix: 24,
            }],
            gateway: Some(Ipv4Addr::new(192, 168, 18, 1)),
            dns: vec![Ipv4Addr::new(192, 168, 18, 1)],
            dns_automatic: true,
        }],
    };
    let event = ServiceMessage::Event(Event::IpConfigAdaptersChanged(adapters));
    assert_eq!(
        encode_line(&event),
        "{\"kind\":\"event\",\"body\":{\"event\":\"ip_config.adapters_changed\",\"data\":{\"adapters\":[{\"id\":\"{A}\",\"name\":\"Wi-Fi\",\"description\":\"Intel(R) Wi-Fi 6 AX201\",\"connected\":true,\"speed_bps\":866000000,\"mac\":\"50-E0-85-49-03-50\",\"dhcp\":true,\"addresses\":[{\"address\":\"192.168.18.7\",\"prefix\":24}],\"gateway\":\"192.168.18.1\",\"dns\":[\"192.168.18.1\"],\"dns_automatic\":true}]}}}\n"
    );
}

#[test]
fn applying_address_settings() {
    use matools_protocol::ip_config::{AddressSettings, ApplyRequest};
    use std::net::Ipv4Addr;

    let fixed: RequestEnvelope = decode_line(
        r#"{"id":4,"method":"ip_config.apply","params":{"adapter_id":"{A}","address":{"mode":"static","address":"192.168.10.50","prefix":24,"gateway":"192.168.10.1"},"dns":["1.1.1.1"]}}"#,
    )
    .unwrap();
    let automatic: RequestEnvelope = decode_line(
        r#"{"id":5,"method":"ip_config.apply","params":{"adapter_id":"{A}","address":{"mode":"dhcp"},"dns":null}}"#,
    )
    .unwrap();

    assert_eq!(
        fixed.request,
        matools_protocol::Request::IpConfigApply(ApplyRequest {
            adapter_id: "{A}".into(),
            address: AddressSettings::Static {
                address: Ipv4Addr::new(192, 168, 10, 50),
                prefix: 24,
                gateway: Some(Ipv4Addr::new(192, 168, 10, 1)),
            },
            dns: Some(vec![Ipv4Addr::new(1, 1, 1, 1)]),
        })
    );
    assert_eq!(
        automatic.request,
        matools_protocol::Request::IpConfigApply(ApplyRequest {
            adapter_id: "{A}".into(),
            address: AddressSettings::Dhcp,
            dns: None,
        })
    );
}

#[test]
fn checking_an_address() {
    use matools_protocol::ip_config::{AddressCheck, CheckAddressReply};

    let reply = ServiceMessage::Reply(ReplyEnvelope {
        id: 6,
        result: Ok(Reply::IpConfigAddressChecked(CheckAddressReply {
            result: AddressCheck::InUse,
        })),
    });
    assert_eq!(
        encode_line(&reply),
        "{\"kind\":\"reply\",\"body\":{\"id\":6,\"result\":{\"Ok\":{\"reply\":\"ip_config.check_address\",\"data\":{\"result\":\"in_use\"}}}}}\n"
    );
}

#[test]
fn a_request_names_its_method_as_on_the_wire() {
    assert_eq!(Request::DhcpStart.method(), "dhcp.start");
    assert_eq!(Request::ServiceStatus.method(), "service.status");
}
