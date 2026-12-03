//! The lines the desktop app's widgets read: their shape is what
//! `app/src/lib/service` expects, so it must not drift.

use matools_protocol::service::{RunningServersReply, Server, ServerChange};
use matools_protocol::{
    Event, Reply, ReplyEnvelope, RequestEnvelope, ServiceMessage, decode_line, encode_line,
};

#[test]
fn asking_for_the_running_servers() {
    let request: RequestEnvelope = decode_line(r#"{"id":7,"method":"service.servers"}"#).unwrap();
    assert_eq!(request.request, matools_protocol::Request::RunningServers);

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
