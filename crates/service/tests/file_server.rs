//! Seam 1: the File Server's FTP, SFTP and HTTP through the service request
//! interface, against the fake host. Clients connect over the fake's TCP
//! network: FTP is spoken line by line, SFTP by a real SSH client, HTTP as
//! a browser or curl would.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use matools_host::User;
use matools_host::adapters::{Adapter as HostAdapter, Ipv4Interface, LinkStatus};
use matools_host::fake::FakeHost;
use matools_host::firewall::RuleProtocol;
use matools_protocol::tftp::{
    FileProtocol, TftpSettings, TftpState, TransferDirection, TransferStatus,
};
use matools_protocol::{ErrorReply, Reply, Request};
use matools_service::{Caller, Service};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, DuplexStream};

const LAB: &str = "{22222222-2222-2222-2222-222222222222}";
const SERVER: Ipv4Addr = Ipv4Addr::new(192, 168, 50, 1);
const SWITCH: Ipv4Addr = Ipv4Addr::new(192, 168, 50, 20);
const ROOT: &str = r"C:\Files";

fn host() -> Arc<FakeHost> {
    let host = Arc::new(FakeHost::new());
    host.set_adapters(vec![HostAdapter {
        id: LAB.into(),
        name: "Ethernet 2".into(),
        description: String::new(),
        status: LinkStatus::Up,
        speed_bps: Some(1_000_000_000),
        mac: None,
        dhcp: false,
        addresses: vec![Ipv4Interface {
            address: SERVER,
            prefix: 24,
        }],
        gateway: None,
        dns: vec![],
        dns_automatic: false,
    }]);
    host.add_folder(ROOT);
    host
}

fn settings(protocol: FileProtocol) -> TftpSettings {
    TftpSettings {
        adapter_id: LAB.into(),
        root: ROOT.into(),
        allow_uploads: false,
        allow_overwrite: false,
        protocol,
        user_name: String::new(),
        password: String::new(),
    }
}

async fn files(service: &Service, request: Request) -> Result<TftpState, ErrorReply> {
    match service.handle(request).await? {
        Reply::TftpState(state) => Ok(state),
        other => panic!("expected the File Server state, got {other:?}"),
    }
}

async fn running_with(settings: TftpSettings) -> (Arc<FakeHost>, Arc<Service>) {
    let host = host();
    let service = Service::new(host.clone());
    files(&service, Request::TftpSaveSettings(settings))
        .await
        .unwrap();
    files(&service, Request::TftpStart).await.unwrap();
    (host, service)
}

/// Waits until no transfer is running.
async fn finished(service: &Service) -> TftpState {
    for _ in 0..500 {
        let state = files(service, Request::TftpState).await.unwrap();
        if !state.transfers.is_empty()
            && state
                .transfers
                .iter()
                .all(|t| t.status != TransferStatus::Active)
        {
            return state;
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    panic!("the transfers never finished");
}

/// 300 KiB that aren't all the same.
fn firmware() -> Vec<u8> {
    (0..300 * 1024).map(|i| (i % 251) as u8).collect()
}

// ---- FTP ----

/// A device speaking FTP on its control connection.
struct Ftp {
    host: Arc<FakeHost>,
    control: BufReader<DuplexStream>,
    /// Ports the device's data connections come from.
    next_port: u16,
}

impl Ftp {
    async fn connect(host: &Arc<FakeHost>) -> Ftp {
        let control = host
            .connect_tcp_from(
                SocketAddr::from((SWITCH, 40_000)),
                SocketAddr::from((SERVER, 21)),
            )
            .unwrap();
        let mut ftp = Ftp {
            host: host.clone(),
            control: BufReader::new(control),
            next_port: 40_001,
        };
        assert!(ftp.reply().await.starts_with("220 "));
        ftp
    }

    /// The next whole reply (all lines of a multi-line one).
    async fn reply(&mut self) -> String {
        let mut reply = String::new();
        loop {
            let mut line = String::new();
            let read =
                tokio::time::timeout(Duration::from_secs(5), self.control.read_line(&mut line))
                    .await
                    .expect("the server answers")
                    .unwrap();
            assert!(read > 0, "the server closed the connection");
            reply.push_str(&line);
            // "123 text" ends a reply; "123-text" goes on.
            if line.len() >= 4 && line.as_bytes()[3] == b' ' && line[..3].parse::<u16>().is_ok() {
                return reply.trim_end().to_string();
            }
        }
    }

    async fn send(&mut self, command: &str) -> String {
        self.control
            .get_mut()
            .write_all(format!("{command}\r\n").as_bytes())
            .await
            .unwrap();
        self.reply().await
    }

    async fn sign_in(&mut self, user: &str, password: &str) -> String {
        assert!(self.send(&format!("USER {user}")).await.starts_with("331 "));
        self.send(&format!("PASS {password}")).await
    }

    /// `PASV`, then connects to the port it names.
    async fn passive(&mut self) -> DuplexStream {
        let reply = self.send("PASV").await;
        assert!(reply.starts_with("227 "), "{reply}");
        let numbers: Vec<u16> = reply[reply.find('(').unwrap() + 1..reply.find(')').unwrap()]
            .split(',')
            .map(|n| n.parse().unwrap())
            .collect();
        assert_eq!(&numbers[..4], &[192, 168, 50, 1]);
        let port = numbers[4] << 8 | numbers[5];
        self.next_port += 1;
        self.host
            .connect_tcp_from(
                SocketAddr::from((SWITCH, self.next_port)),
                SocketAddr::from((SERVER, port)),
            )
            .unwrap()
    }

    /// Runs a command that sends data back, over passive mode: the replies
    /// and everything that came.
    async fn fetch(&mut self, command: &str) -> (String, Vec<u8>, String) {
        let mut data = self.passive().await;
        let first = self.send(command).await;
        let mut received = Vec::new();
        if first.starts_with("150 ") {
            data.read_to_end(&mut received).await.unwrap();
            let last = self.reply().await;
            return (first, received, last);
        }
        (first, received, String::new())
    }

    /// `STOR`s `contents` over passive mode: the two replies.
    async fn store(&mut self, name: &str, contents: &[u8]) -> (String, String) {
        let mut data = self.passive().await;
        let first = self.send(&format!("STOR {name}")).await;
        if !first.starts_with("150 ") {
            return (first, String::new());
        }
        data.write_all(contents).await.unwrap();
        data.shutdown().await.unwrap();
        drop(data);
        (first, self.reply().await)
    }
}

#[tokio::test]
async fn ftp_lists_the_root_folder_and_sends_a_file() {
    let (host, service) = running_with(settings(FileProtocol::Ftp)).await;
    host.set_file(ROOT, "boot.bin", &firmware(), FakeHost::start_time());
    host.set_file(
        format!(r"{ROOT}\cfg"),
        "r1.txt",
        b"hostname r1",
        FakeHost::start_time(),
    );
    let mut ftp = Ftp::connect(&host).await;

    assert!(ftp.sign_in("anonymous", "me@").await.starts_with("230 "));
    assert_eq!(ftp.send("PWD").await, "257 \"/\" is the current folder");
    assert!(ftp.send("TYPE I").await.starts_with("200 "));
    let (opened, listing, sent) = ftp.fetch("LIST").await;
    let listing = String::from_utf8(listing).unwrap();
    let names: Vec<&str> = listing
        .lines()
        .map(|line| line.rsplit(' ').next().unwrap())
        .collect();
    assert!(
        opened.starts_with("150 ") && sent.starts_with("226 "),
        "{opened} / {sent}"
    );
    assert_eq!(names, vec!["cfg", "boot.bin"], "folders first:\n{listing}");
    assert!(listing.starts_with("drwxr-xr-x"));
    assert_eq!(ftp.send("SIZE boot.bin").await, "213 307200");

    let (_, received, done) = ftp.fetch("RETR boot.bin").await;

    assert_eq!(received, firmware());
    assert!(done.starts_with("226 "), "{done}");
    let state = finished(&service).await;
    let transfer = &state.transfers[0];
    assert_eq!(transfer.file, "boot.bin");
    assert_eq!(transfer.client, SWITCH);
    assert_eq!(transfer.direction, TransferDirection::Download);
    assert_eq!(transfer.status, TransferStatus::Done);
    assert_eq!(transfer.transferred, 300 * 1024);
}

#[tokio::test]
async fn ftp_moves_between_folders_without_leaving_the_root() {
    let (host, _service) = running_with(settings(FileProtocol::Ftp)).await;
    host.set_file(
        format!(r"{ROOT}\cfg"),
        "r1.txt",
        b"hostname r1",
        FakeHost::start_time(),
    );
    let mut ftp = Ftp::connect(&host).await;
    ftp.sign_in("anonymous", "").await;

    assert!(ftp.send("CWD cfg").await.starts_with("250 "));
    assert_eq!(ftp.send("PWD").await, "257 \"/cfg\" is the current folder");
    let (_, received, _) = ftp.fetch("RETR r1.txt").await;
    assert_eq!(received, b"hostname r1");
    assert!(ftp.send("CDUP").await.starts_with("250 "));
    assert!(ftp.send("CWD ../../..").await.starts_with("250 "));
    assert_eq!(ftp.send("PWD").await, "257 \"/\" is the current folder");
    assert!(ftp.send("CWD missing").await.starts_with("550 "));
    assert!(
        ftp.send(r"RETR C:\Windows\win.ini")
            .await
            .starts_with("550 ")
    );
    let (refused, _, _) = ftp.fetch("RETR nothing.bin").await;
    assert!(refused.starts_with("550 "), "{refused}");
}

#[tokio::test]
async fn ftp_with_a_user_name_needs_it_and_its_password() {
    let (host, _service) = running_with(TftpSettings {
        user_name: "tech".into(),
        password: "s3cret".into(),
        ..settings(FileProtocol::Ftp)
    })
    .await;
    let mut ftp = Ftp::connect(&host).await;

    assert!(
        ftp.send("PWD").await.starts_with("530 "),
        "nothing before signing in"
    );
    assert!(ftp.sign_in("tech", "wrong").await.starts_with("530 "));
    assert!(ftp.sign_in("anonymous", "").await.starts_with("530 "));
    assert!(ftp.sign_in("tech", "s3cret").await.starts_with("230 "));
    assert!(ftp.send("PWD").await.starts_with("257 "));
}

#[tokio::test]
async fn ftp_uploads_only_when_allowed_and_never_replace_a_file_unless_allowed() {
    let (host, service) = running_with(settings(FileProtocol::Ftp)).await;
    let mut ftp = Ftp::connect(&host).await;
    ftp.sign_in("anonymous", "").await;

    let (refused, _) = ftp.store("backup.cfg", b"config").await;
    assert!(refused.starts_with("550 "), "{refused}");

    let mut allowed = settings(FileProtocol::Ftp);
    allowed.allow_uploads = true;
    files(&service, Request::TftpSaveSettings(allowed.clone()))
        .await
        .unwrap();
    let (opened, done) = ftp.store("backups/r1.cfg", b"hostname r1").await;
    assert!(
        opened.starts_with("150 ") && done.starts_with("226 "),
        "{opened} / {done}"
    );
    assert_eq!(
        host.file(format!(r"{ROOT}\backups"), "r1.cfg").as_deref(),
        Some(&b"hostname r1"[..])
    );
    let (exists, _) = ftp.store("backups/r1.cfg", b"other").await;
    assert!(exists.starts_with("550 "), "{exists}");
    assert!(
        ftp.send("DELE backups/r1.cfg").await.starts_with("550 "),
        "deleting needs replacing allowed"
    );

    allowed.allow_overwrite = true;
    files(&service, Request::TftpSaveSettings(allowed))
        .await
        .unwrap();
    let (_, replaced) = ftp.store("backups/r1.cfg", b"hostname r2").await;
    assert!(replaced.starts_with("226 "), "{replaced}");
    assert_eq!(
        host.file(format!(r"{ROOT}\backups"), "r1.cfg").as_deref(),
        Some(&b"hostname r2"[..])
    );
    assert!(ftp.send("RNFR backups/r1.cfg").await.starts_with("350 "));
    assert!(ftp.send("RNTO r2.cfg").await.starts_with("250 "));
    assert!(ftp.send("MKD images").await.starts_with("257 "));
    assert!(ftp.send("DELE r2.cfg").await.starts_with("250 "));
    assert_eq!(host.file(ROOT, "r2.cfg"), None);

    let state = finished(&service).await;
    let upload = state
        .transfers
        .iter()
        .find(|t| t.direction == TransferDirection::Upload && t.status == TransferStatus::Done)
        .unwrap();
    assert_eq!(upload.file, "backups/r1.cfg");
}

#[tokio::test]
async fn ftp_active_mode_connects_back_to_the_client_only() {
    let (host, _service) = running_with(settings(FileProtocol::Ftp)).await;
    host.set_file(ROOT, "boot.bin", b"tiny", FakeHost::start_time());
    let mut ftp = Ftp::connect(&host).await;
    ftp.sign_in("anonymous", "").await;

    let elsewhere = ftp.send("PORT 10,9,9,9,195,80").await;
    assert!(
        elsewhere.starts_with("504 "),
        "never to another machine: {elsewhere}"
    );
    let mut arrivals = host.listen_tcp_at(SocketAddr::from((SWITCH, 50_000)));
    assert!(
        ftp.send("PORT 192,168,50,20,195,80")
            .await
            .starts_with("200 ")
    );
    assert!(ftp.send("RETR boot.bin").await.starts_with("150 "));
    let (mut data, from) = arrivals.recv().await.unwrap();
    let mut received = Vec::new();
    data.read_to_end(&mut received).await.unwrap();

    assert_eq!(received, b"tiny");
    assert_eq!(from.ip(), std::net::IpAddr::V4(SERVER));
    assert!(ftp.reply().await.starts_with("226 "));
}

#[tokio::test]
async fn ftp_opens_the_control_and_data_ports_in_the_firewall_and_closes_them() {
    let (host, service) = running_with(settings(FileProtocol::Ftp)).await;

    let added = host.recorded_firewall_rule_additions();
    let protocols: Vec<RuleProtocol> = added
        .iter()
        .filter(|r| r.name == "MaTools – File Server")
        .map(|r| r.protocol)
        .collect();
    assert_eq!(
        protocols,
        vec![
            RuleProtocol::Tcp(21),
            RuleProtocol::TcpRange(50_000, 50_099)
        ]
    );
    assert!(host.tcp_listening(SocketAddr::from((SERVER, 21))));
    assert!(!host.udp_bound(SocketAddr::from((SERVER, 69))));

    files(&service, Request::TftpStop).await.unwrap();

    assert!(!host.tcp_listening(SocketAddr::from((SERVER, 21))));
    assert!(
        !host
            .firewall_rules()
            .contains(&"MaTools – File Server".to_string())
    );
}

#[tokio::test]
async fn choosing_another_protocol_while_running_moves_the_server() {
    let (host, service) = running_with(settings(FileProtocol::Tftp)).await;
    assert!(host.udp_bound(SocketAddr::from((SERVER, 69))));

    let state = files(
        &service,
        Request::TftpSaveSettings(settings(FileProtocol::Ftp)),
    )
    .await
    .unwrap();

    assert!(state.running);
    assert!(!host.udp_bound(SocketAddr::from((SERVER, 69))));
    assert!(host.tcp_listening(SocketAddr::from((SERVER, 21))));
}

#[tokio::test]
async fn a_control_port_another_program_holds_is_reported() {
    let host = host();
    host.set_tcp_in_use(SocketAddr::from((SERVER, 21)));
    let service = Service::new(host.clone());
    files(
        &service,
        Request::TftpSaveSettings(settings(FileProtocol::Ftp)),
    )
    .await
    .unwrap();

    let refused = files(&service, Request::TftpStart).await.unwrap_err();

    assert_eq!(refused.code, "port_in_use");
}

// ---- HTTP ----

/// What a web client got back: the status line, the headers (names in
/// lower case) and the body.
struct Response {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Response {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// Sends one request from the switch to port 80 and reads the answer until
/// the server closes the connection.
async fn http(host: &Arc<FakeHost>, request: &[u8]) -> Response {
    http_from(host, 41_000, request).await
}

async fn http_from(host: &Arc<FakeHost>, port: u16, request: &[u8]) -> Response {
    let mut stream = host
        .connect_tcp_from(
            SocketAddr::from((SWITCH, port)),
            SocketAddr::from((SERVER, 80)),
        )
        .unwrap();
    stream.write_all(request).await.unwrap();
    let mut answer = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut answer))
        .await
        .expect("the server answers and closes")
        .unwrap();
    parse_response(&answer)
}

fn parse_response(answer: &[u8]) -> Response {
    let end = answer
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("a whole response head");
    let head = String::from_utf8(answer[..end].to_vec()).unwrap();
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap();
    assert!(status_line.starts_with("HTTP/1.1 "), "{status_line}");
    let status = status_line[9..12].parse().unwrap();
    let headers = lines
        .map(|line| {
            let (name, value) = line.split_once(':').unwrap();
            (name.trim().to_ascii_lowercase(), value.trim().to_string())
        })
        .collect();
    Response {
        status,
        headers,
        body: answer[end + 4..].to_vec(),
    }
}

fn get(path: &str) -> Vec<u8> {
    format!("GET {path} HTTP/1.1\r\nHost: 192.168.50.1\r\n\r\n").into_bytes()
}

fn put(path: &str, contents: &[u8]) -> Vec<u8> {
    let mut request = format!(
        "PUT {path} HTTP/1.1\r\nHost: 192.168.50.1\r\nContent-Length: {}\r\n\r\n",
        contents.len()
    )
    .into_bytes();
    request.extend_from_slice(contents);
    request
}

#[tokio::test]
async fn http_lists_folders_and_sends_files() {
    let (host, service) = running_with(settings(FileProtocol::Http)).await;
    host.set_file(ROOT, "boot.bin", &firmware(), FakeHost::start_time());
    host.set_file(
        format!(r"{ROOT}\cfg"),
        "r1 & r2.txt",
        b"hostname r1",
        FakeHost::start_time(),
    );

    let listing = http(&host, &get("/")).await;
    assert_eq!(listing.status, 200);
    assert!(
        listing
            .header("content-type")
            .unwrap()
            .starts_with("text/html"),
        "{:?}",
        listing.headers
    );
    let page = listing.text();
    let cfg = page.find(r#"href="cfg/""#).expect("a link to the folder");
    let boot = page.find(r#"href="boot.bin""#).expect("a link to the file");
    assert!(cfg < boot, "folders first:\n{page}");

    let file = http(&host, &get("/boot.bin")).await;
    assert_eq!(file.status, 200);
    assert_eq!(file.header("content-length"), Some("307200"));
    assert_eq!(file.body, firmware());
    let state = finished(&service).await;
    let transfer = &state.transfers[0];
    assert_eq!(transfer.file, "boot.bin");
    assert_eq!(transfer.client, SWITCH);
    assert_eq!(transfer.direction, TransferDirection::Download);
    assert_eq!(transfer.status, TransferStatus::Done);
    assert_eq!(transfer.transferred, 300 * 1024);

    let folder = http(&host, &get("/cfg")).await;
    assert_eq!(folder.status, 301, "a folder's address ends in /");
    assert_eq!(folder.header("location"), Some("/cfg/"));
    let inside = http(&host, &get("/cfg/")).await.text();
    assert!(
        inside.contains(r#"href="r1%20%26%20r2.txt""#) && inside.contains("r1 &amp; r2.txt"),
        "names are escaped:\n{inside}"
    );
    let escaped = http(&host, &get("/cfg/r1%20%26%20r2.txt")).await;
    assert_eq!(escaped.body, b"hostname r1");
}

#[tokio::test]
async fn http_head_answers_without_the_file() {
    let (host, service) = running_with(settings(FileProtocol::Http)).await;
    host.set_file(ROOT, "boot.bin", &firmware(), FakeHost::start_time());

    let head = http(
        &host,
        b"HEAD /boot.bin HTTP/1.1\r\nHost: 192.168.50.1\r\n\r\n",
    )
    .await;

    assert_eq!(head.status, 200);
    assert_eq!(head.header("content-length"), Some("307200"));
    assert!(head.body.is_empty());
    let state = files(&service, Request::TftpState).await.unwrap();
    assert!(state.transfers.is_empty(), "HEAD sends no file");
}

#[tokio::test]
async fn http_never_leaves_the_root() {
    let (host, _service) = running_with(settings(FileProtocol::Http)).await;
    host.set_file(r"C:\", "secret.txt", b"not yours", FakeHost::start_time());

    for path in [
        "/../secret.txt",
        "/%2e%2e/secret.txt",
        "/cfg/..%2F..%2Fsecret.txt",
        "/C:%5Csecret.txt",
        "/%5C..%5Csecret.txt",
    ] {
        let response = http(&host, &get(path)).await;
        assert!(
            response.status == 400 || response.status == 404,
            "{path}: {}",
            response.status
        );
        assert!(!response.text().contains("not yours"), "{path}");
    }
    assert_eq!(http(&host, &get("/missing.bin")).await.status, 404);
}

#[tokio::test]
async fn http_with_a_user_name_asks_for_it_and_its_password() {
    let (host, _service) = running_with(TftpSettings {
        user_name: "tech".into(),
        password: "s3cret".into(),
        ..settings(FileProtocol::Http)
    })
    .await;
    host.set_file(ROOT, "boot.bin", b"image", FakeHost::start_time());
    let signed = |credentials: &str| {
        format!(
            "GET /boot.bin HTTP/1.1\r\nHost: 192.168.50.1\r\nAuthorization: Basic {credentials}\r\n\r\n"
        )
        .into_bytes()
    };

    let anonymous = http(&host, &get("/boot.bin")).await;
    assert_eq!(anonymous.status, 401);
    assert!(
        anonymous
            .header("www-authenticate")
            .is_some_and(|v| v.starts_with("Basic ")),
        "{:?}",
        anonymous.headers
    );
    // tech:wrong
    assert_eq!(http(&host, &signed("dGVjaDp3cm9uZw==")).await.status, 401);
    // tech:s3cret
    let signed_in = http(&host, &signed("dGVjaDpzM2NyZXQ=")).await;
    assert_eq!(signed_in.status, 200);
    assert_eq!(signed_in.body, b"image");
}

#[tokio::test]
async fn http_uploads_only_when_allowed_and_never_replace_a_file_unless_allowed() {
    let (host, service) = running_with(settings(FileProtocol::Http)).await;

    let refused = http(&host, &put("/new.cfg", b"one")).await;
    assert_eq!(refused.status, 403);
    assert_eq!(host.file(ROOT, "new.cfg"), None);
    assert!(
        !http(&host, &get("/"))
            .await
            .text()
            .contains("type=\"file\""),
        "no upload button while uploads are off"
    );

    files(
        &service,
        Request::TftpSaveSettings(TftpSettings {
            allow_uploads: true,
            ..settings(FileProtocol::Http)
        }),
    )
    .await
    .unwrap();
    assert!(
        http(&host, &get("/"))
            .await
            .text()
            .contains("type=\"file\"")
    );
    let stored = http(&host, &put("/new.cfg", b"one")).await;
    assert_eq!(stored.status, 201);
    assert_eq!(host.file(ROOT, "new.cfg").as_deref(), Some(&b"one"[..]));
    let state = finished(&service).await;
    assert_eq!(state.transfers[0].direction, TransferDirection::Upload);
    assert_eq!(state.transfers[0].transferred, 3);

    let again = http_from(&host, 41_001, &put("/new.cfg", b"two")).await;
    assert_eq!(again.status, 409);
    assert_eq!(host.file(ROOT, "new.cfg").as_deref(), Some(&b"one"[..]));

    files(
        &service,
        Request::TftpSaveSettings(TftpSettings {
            allow_uploads: true,
            allow_overwrite: true,
            ..settings(FileProtocol::Http)
        }),
    )
    .await
    .unwrap();
    let replaced = http_from(&host, 41_002, &put("/new.cfg", b"two")).await;
    assert!(
        replaced.status == 200 || replaced.status == 201,
        "{}",
        replaced.status
    );
    assert_eq!(host.file(ROOT, "new.cfg").as_deref(), Some(&b"two"[..]));
}

#[tokio::test]
async fn http_answers_a_client_that_waits_for_100_continue() {
    let (host, _service) = running_with(TftpSettings {
        allow_uploads: true,
        ..settings(FileProtocol::Http)
    })
    .await;
    let mut stream = host
        .connect_tcp_from(
            SocketAddr::from((SWITCH, 41_000)),
            SocketAddr::from((SERVER, 80)),
        )
        .unwrap();
    stream
        .write_all(
            b"PUT /big.bin HTTP/1.1\r\nHost: 192.168.50.1\r\nContent-Length: 5\r\nExpect: 100-continue\r\n\r\n",
        )
        .await
        .unwrap();
    let mut interim = vec![0u8; 25];
    tokio::time::timeout(Duration::from_secs(5), stream.read_exact(&mut interim))
        .await
        .expect("the server says go on")
        .unwrap();
    assert_eq!(&interim, b"HTTP/1.1 100 Continue\r\n\r\n");
    stream.write_all(b"hello").await.unwrap();
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).await.unwrap();

    assert_eq!(parse_response(&answer).status, 201);
    assert_eq!(host.file(ROOT, "big.bin").as_deref(), Some(&b"hello"[..]));
}

#[tokio::test]
async fn http_opens_port_80_in_the_firewall_and_closes_it() {
    let (host, service) = running_with(settings(FileProtocol::Http)).await;

    let protocols: Vec<RuleProtocol> = host
        .recorded_firewall_rule_additions()
        .iter()
        .filter(|r| r.name == "MaTools – File Server")
        .map(|r| r.protocol)
        .collect();
    assert_eq!(protocols, vec![RuleProtocol::Tcp(80)]);
    assert!(host.tcp_listening(SocketAddr::from((SERVER, 80))));

    files(&service, Request::TftpStop).await.unwrap();

    assert!(!host.tcp_listening(SocketAddr::from((SERVER, 80))));
    assert!(
        !host
            .firewall_rules()
            .contains(&"MaTools – File Server".to_string())
    );
}

// ---- SFTP ----

struct TrustingClient;

impl russh::client::Handler for TrustingClient {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        _key: &russh::keys::PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        Ok(true)
    }
}

/// Connects a real SSH client from the switch and signs in: the SFTP
/// session, or `None` if signing in failed.
async fn sftp(
    host: &Arc<FakeHost>,
    user: &str,
    password: Option<&str>,
) -> Option<russh_sftp::client::SftpSession> {
    let stream = host
        .connect_tcp_from(
            SocketAddr::from((SWITCH, 40_100)),
            SocketAddr::from((SERVER, 22)),
        )
        .unwrap();
    let config = Arc::new(russh::client::Config::default());
    let mut session = russh::client::connect_stream(config, stream, TrustingClient)
        .await
        .unwrap();
    let signed_in = match password {
        Some(password) => session.authenticate_password(user, password).await,
        None => session.authenticate_none(user).await,
    }
    .unwrap()
    .success();
    if !signed_in {
        return None;
    }
    let channel = session.channel_open_session().await.unwrap();
    channel.request_subsystem(true, "sftp").await.unwrap();
    let sftp = russh_sftp::client::SftpSession::new(channel.into_stream())
        .await
        .unwrap();
    // The session lives as long as the test needs it.
    std::mem::forget(session);
    Some(sftp)
}

#[tokio::test]
async fn sftp_lists_and_sends_files_with_its_own_key() {
    let (host, service) = running_with(settings(FileProtocol::Sftp)).await;
    host.set_file(ROOT, "boot.bin", &firmware(), FakeHost::start_time());
    host.set_file(
        format!(r"{ROOT}\cfg"),
        "r1.txt",
        b"hostname r1",
        FakeHost::start_time(),
    );
    let client = sftp(&host, "anyone", None)
        .await
        .expect("anyone may sign in");

    let mut names: Vec<String> = client
        .read_dir("/")
        .await
        .unwrap()
        .map(|entry| entry.file_name())
        .collect();
    names.sort();
    assert_eq!(names, vec!["boot.bin", "cfg"]);
    assert_eq!(client.read("/cfg/r1.txt").await.unwrap(), b"hostname r1");
    assert_eq!(client.read("boot.bin").await.unwrap(), firmware());
    assert!(client.read("../outside.txt").await.is_err());

    let state = finished(&service).await;
    assert!(
        state
            .host_key
            .as_deref()
            .is_some_and(|k| k.starts_with("SHA256:"))
    );
    let download = state
        .transfers
        .iter()
        .find(|t| t.file == "boot.bin")
        .unwrap();
    assert_eq!(download.status, TransferStatus::Done);
    assert_eq!(download.transferred, 300 * 1024);
    assert_eq!(download.client, SWITCH);
}

#[tokio::test]
async fn sftp_with_a_user_name_needs_its_password() {
    let (host, _service) = running_with(TftpSettings {
        user_name: "tech".into(),
        password: "s3cret".into(),
        ..settings(FileProtocol::Sftp)
    })
    .await;

    assert!(sftp(&host, "tech", None).await.is_none());
    assert!(sftp(&host, "tech", Some("wrong")).await.is_none());
    assert!(sftp(&host, "tech", Some("s3cret")).await.is_some());
}

#[tokio::test]
async fn sftp_uploads_when_allowed() {
    let (host, service) = running_with(TftpSettings {
        allow_uploads: true,
        ..settings(FileProtocol::Sftp)
    })
    .await;
    let client = sftp(&host, "anyone", None).await.unwrap();

    client.create_dir("backups").await.unwrap();
    client.write("backups/r1.cfg", &firmware()).await.unwrap();
    // `write` opens with create-and-truncate, so replacing needs allowing.
    assert!(client.write("backups/r1.cfg", b"again").await.is_err());
    assert!(client.remove_file("backups/r1.cfg").await.is_err());

    assert_eq!(
        host.file(format!(r"{ROOT}\backups"), "r1.cfg"),
        Some(firmware())
    );
    let state = finished(&service).await;
    let upload = state
        .transfers
        .iter()
        .find(|t| t.status == TransferStatus::Done)
        .unwrap();
    assert_eq!(upload.direction, TransferDirection::Upload);
    assert_eq!(upload.file, "backups/r1.cfg");
}

#[tokio::test]
async fn the_sftp_key_is_made_once_and_kept() {
    let (host, service) = running_with(settings(FileProtocol::Sftp)).await;
    let first = files(&service, Request::TftpState)
        .await
        .unwrap()
        .host_key
        .unwrap();
    files(&service, Request::TftpStop).await.unwrap();

    let again = Service::new(host.clone());
    let state = files(&again, Request::TftpState).await.unwrap();

    assert_eq!(
        state.host_key.as_deref(),
        Some(first.as_str()),
        "shown before starting"
    );
    files(&again, Request::TftpStart).await.unwrap();
    assert!(host.tcp_listening(SocketAddr::from((SERVER, 22))));
    assert_eq!(
        files(&again, Request::TftpState).await.unwrap().host_key,
        Some(first)
    );
}

// ---- Whose rights ----

const ALICE: &str = "S-1-5-21-1000-2000-3000-1001";

async fn files_for(
    service: &Service,
    caller: &Caller,
    request: Request,
) -> Result<TftpState, ErrorReply> {
    match service.handle_from(caller, request).await? {
        Reply::TftpState(state) => Ok(state),
        other => panic!("expected the File Server state, got {other:?}"),
    }
}

#[tokio::test]
async fn clients_reach_only_what_the_user_who_started_it_could() {
    let host = host();
    host.set_file(ROOT, "boot.bin", b"boot", FakeHost::start_time());
    host.set_file(
        format!(r"{ROOT}\private"),
        "keys.txt",
        b"secret",
        FakeHost::start_time(),
    );
    host.set_folder_off_limits(ALICE, format!(r"{ROOT}\private"));
    let service = Service::new(host.clone());
    let alice = Caller::User(User::named(ALICE));
    files_for(
        &service,
        &alice,
        Request::TftpSaveSettings(settings(FileProtocol::Ftp)),
    )
    .await
    .unwrap();
    files_for(&service, &alice, Request::TftpStart)
        .await
        .unwrap();
    let mut ftp = Ftp::connect(&host).await;
    ftp.sign_in("anonymous", "me@").await;
    assert!(ftp.send("TYPE I").await.starts_with("200 "));

    let (_, received, done) = ftp.fetch("RETR boot.bin").await;
    let refused = ftp.send("RETR private/keys.txt").await;

    assert_eq!(received, b"boot");
    assert!(done.starts_with("226 "), "{done}");
    assert!(refused.starts_with("550 "), "{refused}");
}

#[tokio::test]
async fn a_root_the_user_cannot_open_is_refused() {
    let host = host();
    host.set_folder_off_limits(ALICE, ROOT);
    let service = Service::new(host.clone());
    let alice = Caller::User(User::named(ALICE));
    files_for(
        &service,
        &alice,
        Request::TftpSaveSettings(settings(FileProtocol::Ftp)),
    )
    .await
    .unwrap();

    let refused = files_for(&service, &alice, Request::TftpStart)
        .await
        .unwrap_err();

    assert_eq!(refused.code, "root_denied");
    assert!(!host.tcp_listening(SocketAddr::from((SERVER, 21))));
}

#[tokio::test]
async fn windows_own_folders_can_never_be_the_root() {
    let service = Service::new(host());

    for root in [
        r"C:\Windows\Temp",
        r"C:\",
        r"c:\program files",
        r"C:\ProgramData\MaTools",
    ] {
        let refused = files(
            &service,
            Request::TftpSaveSettings(TftpSettings {
                root: root.into(),
                ..settings(FileProtocol::Tftp)
            }),
        )
        .await
        .unwrap_err();

        assert_eq!(refused.code, "system_folder", "{root}");
    }
}

#[tokio::test]
async fn an_app_whose_user_is_unknown_cannot_start_it() {
    let host = host();
    let service = Service::new(host.clone());
    files(
        &service,
        Request::TftpSaveSettings(settings(FileProtocol::Ftp)),
    )
    .await
    .unwrap();

    let refused = files_for(&service, &Caller::Unknown, Request::TftpStart)
        .await
        .unwrap_err();

    // Refused before it reaches the files: an unknown account may not
    // change the PC at all (ADR 0005).
    assert_eq!(refused.code, "needs_approval");
}

#[tokio::test]
async fn http_answers_only_to_this_pcs_own_names() {
    let (host, _service) = running_with(settings(FileProtocol::Http)).await;

    let rebound = http(&host, b"GET / HTTP/1.1\r\nHost: evil.example.com\r\n\r\n").await;
    let own = http(&host, b"GET / HTTP/1.1\r\nHost: lab-pc.example.com\r\n\r\n").await;

    assert_eq!(rebound.status, 421);
    assert_eq!(own.status, 200);
}

#[tokio::test]
async fn http_shows_an_uploaded_page_without_letting_it_run() {
    let (host, _service) = running_with(settings(FileProtocol::Http)).await;
    host.set_file(
        ROOT,
        "page.html",
        b"<script>1</script>",
        FakeHost::start_time(),
    );
    host.set_file(ROOT, "r1.cfg", b"hostname r1", FakeHost::start_time());

    let page = http(&host, &get("/page.html")).await;
    let config = http(&host, &get("/r1.cfg")).await;

    assert_eq!(page.header("content-security-policy"), Some("sandbox"));
    assert_eq!(page.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(config.header("content-security-policy"), None);
}
