//! What the File Server's HTTP needs, without any sockets: reading a
//! request head, turning its path into names under the root folder,
//! Basic sign-in, and the folder listing page.
//!
//! One request per connection (`Connection: close`), so there is no
//! keep-alive or chunked encoding to read.

use std::fmt::Write as _;

use crate::ftp::{self, Entry};
use crate::tftp::safe_part;

/// Request heads longer than this are refused.
pub const LONGEST_HEAD: usize = 16 * 1024;

/// The realm browsers show when asking for a user name and password.
pub const REALM: &str = "MaTools File Server";

/// A request's first line and headers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestHead {
    /// `GET`, `HEAD`, `PUT`… as sent (methods are case-sensitive).
    pub method: String,
    /// The path and query, e.g. `/cfg/r1.txt`.
    pub target: String,
    /// Names in lower case, values trimmed.
    pub headers: Vec<(String, String)>,
}

impl RequestHead {
    /// Reads the head (everything before the blank line). `None` if it
    /// isn't HTTP/1.x.
    pub fn parse(head: &[u8]) -> Option<RequestHead> {
        let head = std::str::from_utf8(head).ok()?;
        let mut lines = head.split("\r\n").filter(|line| !line.is_empty());
        let mut first = lines.next()?.split(' ');
        let (method, target, version) = (first.next()?, first.next()?, first.next()?);
        if first.next().is_some() || !version.starts_with("HTTP/1.") || method.is_empty() {
            return None;
        }
        let headers = lines
            .map(|line| {
                let (name, value) = line.split_once(':')?;
                Some((name.trim().to_ascii_lowercase(), value.trim().to_string()))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(RequestHead {
            method: method.to_string(),
            target: target.to_string(),
            headers,
        })
    }

    /// The first header called `name` (lower case).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// Where the head ends: the index just after the blank line.
pub fn head_end(received: &[u8]) -> Option<usize> {
    received
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|at| at + 4)
}

/// A request's path as names under the root folder, and whether it ended
/// in `/` (a folder's address). Each name is percent-decoded and then
/// checked like every File Server name (see [`safe_part`]), so `..`, `\`,
/// `:` and the like are refused also when encoded. `None` if refused.
pub fn path(target: &str) -> Option<(Vec<String>, bool)> {
    let path = target.split(['?', '#']).next().unwrap_or_default();
    let rest = path.strip_prefix('/')?;
    let mut parts = Vec::new();
    for raw in rest.split('/').filter(|raw| !raw.is_empty()) {
        let name = percent_decode(raw)?;
        if !safe_part(&name) {
            return None;
        }
        parts.push(name);
    }
    Some((parts, path.ends_with('/')))
}

fn percent_decode(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// `name` made safe for a URL path: all but `A-Z a-z 0-9 - . _ ~` as `%XX`.
pub fn percent_encode(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(byte as char);
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// `text` safe inside HTML text and quoted attributes.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// The user name and password of an `Authorization: Basic …` header.
pub fn basic_credentials(authorization: &str) -> Option<(String, String)> {
    let (scheme, encoded) = authorization.trim().split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("basic") {
        return None;
    }
    let decoded = String::from_utf8(base64_decode(encoded.trim())?).ok()?;
    let (user, password) = decoded.split_once(':')?;
    Some((user.to_string(), password.to_string()))
}

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let text = text.trim_end_matches('=').as_bytes();
    if text.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    for chunk in text.chunks(4) {
        let mut bits = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            bits |= value(c)? << (18 - 6 * i);
        }
        let bytes = bits.to_be_bytes();
        out.extend_from_slice(&bytes[1..chunk.len()]);
    }
    Some(out)
}

/// The `Content-Type` for a file, by its extension.
pub fn content_type(name: &str) -> &'static str {
    let extension = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "txt" | "cfg" | "conf" | "log" | "ini" | "csv" => "text/plain; charset=utf-8",
        "htm" | "html" => "text/html; charset=utf-8",
        "json" => "application/json",
        "xml" => "application/xml",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

/// Whether a browser would run scripts in a file of this kind.
pub fn can_run_scripts(name: &str) -> bool {
    let kind = content_type(name);
    kind.starts_with("text/html") || kind.ends_with("xml")
}

/// Whether a request's `Host` is this PC: an IP address, a name without
/// dots, or the PC's own name in a domain. A web page elsewhere can have its
/// own name lead to this PC (DNS rebinding) and would then be let in as if
/// it came from here; its `Host` gives it away. Old clients send none.
pub fn names_this_pc(host: Option<&str>, computer: &str) -> bool {
    let Some(host) = host else {
        return true;
    };
    let name = match host.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => host,
    };
    let name = name.trim_end_matches('.');
    if name.parse::<std::net::Ipv4Addr>().is_ok() || !name.contains('.') {
        return true;
    }
    !computer.is_empty()
        && name
            .split('.')
            .next()
            .is_some_and(|first| first.eq_ignore_ascii_case(computer))
}

/// The reason phrase for the statuses the File Server sends.
pub fn reason(status: u16) -> &'static str {
    match status {
        100 => "Continue",
        200 => "OK",
        201 => "Created",
        301 => "Moved Permanently",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        411 => "Length Required",
        413 => "Content Too Large",
        421 => "Misdirected Request",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        _ => "",
    }
}

/// A response head: the status line, `headers`, and the ones every answer
/// carries (the connection closes after it).
pub fn response_head(status: u16, headers: &[(&str, String)]) -> String {
    let mut head = format!("HTTP/1.1 {status} {}\r\n", reason(status));
    for (name, value) in headers {
        let _ = write!(head, "{name}: {value}\r\n");
    }
    head.push_str(
        "Server: MaTools File Server\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
    );
    head
}

/// The page for a folder: `shown` is its path (`/`, `/cfg/`), `entries`
/// its contents (folders first, as given). With `uploads`, it has a button
/// that sends files with `PUT`.
pub fn listing(shown: &str, entries: &[Entry], uploads: bool) -> String {
    let title = escape(&format!("Index of {shown}"));
    let mut page = format!(
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>{title}</title><style>{STYLE}</style></head><body>\n\
         <h1>{title}</h1>\n<table>\n<tr><th>Name</th><th>Size</th><th>Modified (UTC)</th></tr>\n"
    );
    if shown != "/" {
        page.push_str("<tr><td><a href=\"../\">../</a></td><td></td><td></td></tr>\n");
    }
    for entry in entries {
        let (link, name, size) = if entry.folder {
            (
                format!("{}/", percent_encode(&entry.name)),
                format!("{}/", escape(&entry.name)),
                String::new(),
            )
        } else {
            (
                percent_encode(&entry.name),
                escape(&entry.name),
                size(entry.size),
            )
        };
        let _ = writeln!(
            page,
            "<tr><td><a href=\"{link}\">{name}</a></td><td>{size}</td><td>{}</td></tr>",
            modified(entry)
        );
    }
    page.push_str("</table>\n");
    if uploads {
        page.push_str(UPLOAD);
    }
    page.push_str("<p class=\"by\">MaTools File Server</p>\n</body></html>\n");
    page
}

const STYLE: &str = "body{font:14px system-ui,sans-serif;margin:2em;color:#222}\
table{border-collapse:collapse}td,th{padding:.25em 1.5em .25em 0;text-align:left}\
td:nth-child(2){text-align:right}a{color:#0b62c4;text-decoration:none}a:hover{text-decoration:underline}\
form{margin-top:1.5em}.by{color:#888;margin-top:2em;font-size:12px}";

const UPLOAD: &str = "<form id=\"upload\"><input type=\"file\" id=\"files\" multiple> \
<button>Upload</button> <span id=\"message\"></span></form>\n<script>\n\
document.getElementById('upload').onsubmit = async (event) => {\n\
  event.preventDefault();\n\
  const message = document.getElementById('message');\n\
  for (const file of document.getElementById('files').files) {\n\
    message.textContent = 'Uploading ' + file.name + '…';\n\
    const answer = await fetch(encodeURIComponent(file.name), { method: 'PUT', body: file });\n\
    if (!answer.ok) { message.textContent = file.name + ': ' + (await answer.text()); return; }\n\
  }\n\
  location.reload();\n\
};\n</script>\n";

/// `512 B`, `12 KB`, `2.4 MB`, as the widget shows sizes.
fn size(bytes: u64) -> String {
    const KB: u64 = 1024;
    match bytes {
        b if b < KB => format!("{b} B"),
        b if b < KB * KB => format!("{} KB", (b + KB / 2) / KB),
        b if b < KB * KB * KB => format!("{:.1} MB", b as f64 / (KB * KB) as f64),
        b => format!("{:.2} GB", b as f64 / (KB * KB * KB) as f64),
    }
}

/// `2026-12-21 16:20`.
fn modified(entry: &Entry) -> String {
    let stamp = ftp::timestamp(entry.modified);
    format!(
        "{}-{}-{} {}:{}",
        &stamp[0..4],
        &stamp[4..6],
        &stamp[6..8],
        &stamp[8..10],
        &stamp[10..12]
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn only_addresses_and_names_of_this_pc_are_answered() {
        for host in [
            None,
            Some("192.168.50.1"),
            Some("192.168.50.1:80"),
            Some("localhost"),
            Some("files"),
            Some("lab-pc.corp.example.com"),
            Some("LAB-PC.local."),
        ] {
            assert!(names_this_pc(host, "LAB-PC"), "{host:?}");
        }
        for host in [
            "evil.example.com",
            "evil.example.com:80",
            "192.168.50.1.example.com",
        ] {
            assert!(!names_this_pc(Some(host), "LAB-PC"), "{host}");
            assert!(!names_this_pc(Some(host), ""), "{host}");
        }
    }

    #[test]
    fn reads_a_request_head() {
        let head = RequestHead::parse(
            b"GET /cfg/r1.txt?x=1 HTTP/1.1\r\nHost: 192.168.50.1\r\nAuthorization:  Basic abc \r\n",
        )
        .unwrap();
        assert_eq!(head.method, "GET");
        assert_eq!(head.target, "/cfg/r1.txt?x=1");
        assert_eq!(head.header("host"), Some("192.168.50.1"));
        assert_eq!(head.header("authorization"), Some("Basic abc"));
        assert_eq!(head.header("range"), None);
    }

    #[test]
    fn refuses_what_isnt_http_1() {
        assert_eq!(RequestHead::parse(b"GET /\r\n"), None);
        assert_eq!(RequestHead::parse(b"GET / HTTP/2\r\n"), None);
        assert_eq!(RequestHead::parse(b"GET / HTTP/1.1\r\nno colon\r\n"), None);
        assert_eq!(RequestHead::parse(b"SSH-2.0-OpenSSH\r\n"), None);
    }

    #[test]
    fn finds_the_end_of_the_head() {
        assert_eq!(head_end(b"GET / HTTP/1.1\r\n\r\nbody"), Some(18));
        assert_eq!(head_end(b"GET / HTTP/1.1\r\n"), None);
    }

    #[test]
    fn a_path_becomes_names_under_the_root() {
        assert_eq!(path("/"), Some((vec![], true)));
        assert_eq!(
            path("/cfg/r1%20%26%20r2.txt?download"),
            Some((vec!["cfg".into(), "r1 & r2.txt".into()], false))
        );
        assert_eq!(path("/cfg/"), Some((vec!["cfg".into()], true)));
        assert_eq!(
            path("//cfg//old/"),
            Some((vec!["cfg".into(), "old".into()], true))
        );
        assert_eq!(
            path("/caf%C3%A9.txt"),
            Some((vec!["café.txt".into()], false))
        );
    }

    #[test]
    fn a_path_cannot_leave_the_root() {
        for refused in [
            "/../secret.txt",
            "/%2e%2e/secret.txt",
            "/cfg/..%2F..%2Fsecret.txt",
            "/C:%5Csecret.txt",
            "/%5C..%5Csecret.txt",
            "/./x",
            "/file.txt:stream",
            "/bad%zz",
            "/%FF",
            "http://example.com/x",
            "*",
        ] {
            assert_eq!(path(refused), None, "{refused}");
        }
    }

    #[test]
    fn encodes_names_for_links() {
        assert_eq!(percent_encode("r1 & r2.txt"), "r1%20%26%20r2.txt");
        assert_eq!(percent_encode("café"), "caf%C3%A9");
        assert_eq!(percent_encode("a-b_c.d~e"), "a-b_c.d~e");
    }

    #[test]
    fn escapes_html() {
        assert_eq!(
            escape("<a href=\"x\">'&'"),
            "&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;"
        );
    }

    #[test]
    fn reads_basic_credentials() {
        assert_eq!(
            basic_credentials("Basic dGVjaDpzM2NyZXQ="),
            Some(("tech".into(), "s3cret".into()))
        );
        assert_eq!(
            basic_credentials("basic dTpwOnc="),
            Some(("u".into(), "p:w".into())),
            "the password may hold a colon"
        );
        assert_eq!(basic_credentials("Bearer dGVjaDpzM2NyZXQ="), None);
        assert_eq!(basic_credentials("Basic !!!"), None);
        assert_eq!(basic_credentials("Basic dGVjaA=="), None, "no colon");
    }

    #[test]
    fn picks_a_content_type() {
        assert_eq!(content_type("R1.CFG"), "text/plain; charset=utf-8");
        assert_eq!(content_type("boot.bin"), "application/octet-stream");
        assert_eq!(content_type("README"), "application/octet-stream");
    }

    #[test]
    fn a_response_head_closes_the_connection() {
        let head = response_head(404, &[("Content-Length", "9".into())]);
        assert!(head.starts_with("HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\n"));
        assert!(head.contains("Connection: close\r\n"));
        assert!(head.ends_with("\r\n\r\n"));
    }

    fn entry(name: &str, folder: bool, size: u64) -> Entry {
        Entry {
            name: name.into(),
            folder,
            size,
            modified: UNIX_EPOCH + Duration::from_secs(1_797_870_000),
        }
    }

    #[test]
    fn a_listing_links_every_entry() {
        let page = listing(
            "/cfg/",
            &[entry("old", true, 0), entry("<r1>.txt", false, 307_200)],
            false,
        );
        assert!(page.contains("<title>Index of /cfg/</title>"));
        assert!(page.contains("<a href=\"../\">../</a>"));
        assert!(page.contains("<a href=\"old/\">old/</a>"));
        assert!(page.contains("<a href=\"%3Cr1%3E.txt\">&lt;r1&gt;.txt</a></td><td>300 KB</td>"));
        assert!(page.contains("2026-12-21 "));
        assert!(!page.contains("type=\"file\""));
    }

    #[test]
    fn the_root_listing_has_no_way_up_and_uploads_when_allowed() {
        let page = listing("/", &[], true);
        assert!(!page.contains("href=\"../\""));
        assert!(page.contains("type=\"file\""));
        assert!(page.contains("method: 'PUT'"));
    }
}
