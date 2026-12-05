//! FTP (RFC 959, with RFC 2428 extended passive/active and RFC 3659 sizes,
//! times and machine listings): reading commands and writing the lines the
//! File Server sends. The conversation itself runs in the service.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::SystemTime;

use crate::syslog_files::LocalTime;
use crate::tftp::safe_part;

/// The control port.
pub const PORT: u16 = 21;

/// One command from the client: `RETR boot.bin` is verb `RETR`, argument
/// `boot.bin`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// In capitals.
    pub verb: String,
    /// What follows the verb and one space, as sent (may be empty).
    pub argument: String,
}

impl Command {
    /// Reads one line (without its line ending).
    pub fn parse(line: &str) -> Command {
        let line = line.trim_end_matches(['\r', '\n']);
        let (verb, argument) = line.split_once(' ').unwrap_or((line, ""));
        Command {
            verb: verb.trim().to_ascii_uppercase(),
            argument: argument.to_string(),
        }
    }
}

/// Where `path` leads from the folder `current` (both under the root): `/`
/// starts at the root, `..` goes up (never above the root), `.` stays, and
/// `/` or `\` separate folders. `None` if a name can't be used (see
/// [`safe_part`]).
pub fn resolve(current: &[String], path: &str) -> Option<Vec<String>> {
    let mut parts: Vec<String> = if path.starts_with(['/', '\\']) {
        Vec::new()
    } else {
        current.to_vec()
    };
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            name if safe_part(name) => parts.push(name.to_string()),
            _ => return None,
        }
    }
    Some(parts)
}

/// How a client sees a folder: `/` for the root, `/cfg/old` below it.
pub fn display(parts: &[String]) -> String {
    format!("/{}", parts.join("/"))
}

/// Quotes a path for a `257` reply: a `"` in it is doubled.
pub fn quoted(path: &str) -> String {
    format!("\"{}\"", path.replace('"', "\"\""))
}

/// The `227` reply to `PASV`: where to connect for the data.
pub fn passive_reply(address: Ipv4Addr, port: u16) -> String {
    let [a, b, c, d] = address.octets();
    format!(
        "227 Entering Passive Mode ({a},{b},{c},{d},{},{})",
        port >> 8,
        port & 0xff
    )
}

/// The `229` reply to `EPSV`.
pub fn extended_passive_reply(port: u16) -> String {
    format!("229 Entering Extended Passive Mode (|||{port}|)")
}

/// The address in a `PORT h1,h2,h3,h4,p1,p2` argument.
pub fn parse_port(argument: &str) -> Option<SocketAddrV4> {
    let numbers: Vec<u8> = argument
        .trim()
        .split(',')
        .map(|n| n.trim().parse().ok())
        .collect::<Option<_>>()?;
    let [a, b, c, d, high, low] = numbers[..] else {
        return None;
    };
    Some(SocketAddrV4::new(
        Ipv4Addr::new(a, b, c, d),
        u16::from(high) << 8 | u16::from(low),
    ))
}

/// The IPv4 address in an `EPRT |1|address|port|` argument.
pub fn parse_extended_port(argument: &str) -> Option<SocketAddrV4> {
    let argument = argument.trim();
    let delimiter = argument.chars().next()?;
    let fields: Vec<&str> = argument.split(delimiter).collect();
    let ["", "1", address, port, ""] = fields[..] else {
        return None;
    };
    match SocketAddr::new(address.parse().ok()?, port.parse().ok()?) {
        SocketAddr::V4(v4) => Some(v4),
        SocketAddr::V6(_) => None,
    }
}

/// A file or folder as listings show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub folder: bool,
    pub size: u64,
    pub modified: SystemTime,
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// One line of a `LIST`, as `ls -l` writes it (what most clients and
/// devices expect): the time for files changed in the last six months,
/// else the year.
pub fn list_line(entry: &Entry, now: SystemTime) -> String {
    let at = LocalTime::at(entry.modified, 0);
    let recent = now
        .duration_since(entry.modified)
        .map_or(true, |age| age.as_secs() < 180 * 86_400);
    let when = if recent {
        format!("{:02}:{:02}", at.hour, at.minute)
    } else {
        format!("{:>5}", at.year)
    };
    format!(
        "{} 1 owner group {:>13} {} {:>2} {} {}",
        if entry.folder {
            "drwxr-xr-x"
        } else {
            "-rw-r--r--"
        },
        entry.size,
        MONTHS[(at.month - 1) as usize],
        at.day,
        when,
        entry.name
    )
}

/// The facts of an `MLSD` / `MLST` line, without the name:
/// `type=file;size=5;modify=20261205101500;`.
pub fn facts(entry: &Entry) -> String {
    if entry.folder {
        format!("type=dir;modify={};", timestamp(entry.modified))
    } else {
        format!(
            "type=file;size={};modify={};",
            entry.size,
            timestamp(entry.modified)
        )
    }
}

/// `YYYYMMDDHHMMSS` in UTC, as `MDTM` and `MLSD` give times.
pub fn timestamp(time: SystemTime) -> String {
    let at = LocalTime::at(time, 0);
    format!(
        "{:04}{:02}{:02}{:02}{:02}{:02}",
        at.year, at.month, at.day, at.hour, at.minute, at.second
    )
}

/// The `211` reply to `FEAT`.
pub const FEATURES: &str = "211-Features:\r\n EPRT\r\n EPSV\r\n MDTM\r\n MLST type*;size*;modify*;\r\n PASV\r\n REST STREAM\r\n SIZE\r\n UTF8\r\n211 End\r\n";

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    fn parts(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn a_command_is_its_verb_in_capitals_and_the_rest() {
        assert_eq!(
            Command::parse("retr my file.bin\r\n"),
            Command {
                verb: "RETR".into(),
                argument: "my file.bin".into()
            }
        );
        assert_eq!(Command::parse("PWD").argument, "");
    }

    #[test]
    fn paths_resolve_from_the_current_folder_and_never_leave_the_root() {
        let cfg = parts(&["cfg"]);
        assert_eq!(resolve(&cfg, "a.txt"), Some(parts(&["cfg", "a.txt"])));
        assert_eq!(resolve(&cfg, "/fw/b.bin"), Some(parts(&["fw", "b.bin"])));
        assert_eq!(resolve(&cfg, "../../.."), Some(vec![]));
        assert_eq!(resolve(&cfg, ".\\old"), Some(parts(&["cfg", "old"])));
        assert_eq!(resolve(&cfg, "C:\\Windows"), None);
        assert_eq!(resolve(&cfg, "a.txt:stream"), None);
        assert_eq!(display(&parts(&["cfg", "old"])), "/cfg/old");
        assert_eq!(display(&[]), "/");
        assert_eq!(quoted("/a \"b\""), "\"/a \"\"b\"\"\"");
    }

    #[test]
    fn passive_and_active_addresses_are_written_and_read() {
        assert_eq!(
            passive_reply(Ipv4Addr::new(10, 0, 0, 1), 50_001),
            "227 Entering Passive Mode (10,0,0,1,195,81)"
        );
        assert_eq!(
            extended_passive_reply(50_001),
            "229 Entering Extended Passive Mode (|||50001|)"
        );
        assert_eq!(
            parse_port("10,0,0,20,195,81"),
            Some(SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 20), 50_001))
        );
        assert_eq!(parse_port("10,0,0,20,195"), None);
        assert_eq!(parse_port("10,0,0,300,1,1"), None);
        assert_eq!(
            parse_extended_port("|1|10.0.0.20|6446|"),
            Some(SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 20), 6446))
        );
        assert_eq!(parse_extended_port("|2|::1|6446|"), None);
    }

    #[test]
    fn listings_look_like_ls_and_mlsd() {
        // 2026-12-05 10:15:30 UTC.
        let modified = UNIX_EPOCH + Duration::from_secs(1_796_465_730);
        let file = Entry {
            name: "boot.bin".into(),
            folder: false,
            size: 1300,
            modified,
        };
        let folder = Entry {
            name: "cfg".into(),
            folder: true,
            size: 0,
            modified,
        };
        let soon = modified + Duration::from_secs(86_400);
        let next_year = modified + Duration::from_secs(365 * 86_400);

        assert_eq!(
            list_line(&file, soon),
            "-rw-r--r-- 1 owner group          1300 Dec  5 10:15 boot.bin"
        );
        assert_eq!(
            list_line(&folder, next_year),
            "drwxr-xr-x 1 owner group             0 Dec  5  2026 cfg"
        );
        assert_eq!(timestamp(modified), "20261205101530");
        assert_eq!(facts(&file), "type=file;size=1300;modify=20261205101530;");
        assert_eq!(facts(&folder), "type=dir;modify=20261205101530;");
    }
}
