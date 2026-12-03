//! Syslog messages as devices send them over UDP: the classic BSD format
//! (RFC 3164, including Cisco IOS's variants) and RFC 5424.
//!
//! Only what MaTools shows is read: severity, facility, the sending device's
//! name if it gives one, and the text. The device's own timestamp is skipped:
//! lab gear often has no clock set, so the time a message arrived is used.

/// How serious a message is, from the PRI value. Lower is worse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Emergency = 0,
    Alert = 1,
    Critical = 2,
    Error = 3,
    Warning = 4,
    Notice = 5,
    Info = 6,
    Debug = 7,
}

impl Severity {
    /// The severity with this code (0–7); codes above 7 count as debug.
    pub fn from_code(code: u8) -> Severity {
        match code {
            0 => Severity::Emergency,
            1 => Severity::Alert,
            2 => Severity::Critical,
            3 => Severity::Error,
            4 => Severity::Warning,
            5 => Severity::Notice,
            6 => Severity::Info,
            _ => Severity::Debug,
        }
    }
}

/// One received message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// 0–23, e.g. 1 for user-level, 23 for local7.
    pub facility: u8,
    pub severity: Severity,
    /// The name the device gave itself, if the message carries one.
    pub hostname: Option<String>,
    /// What happened, including the program or mnemonic that says it (e.g.
    /// `%LINK-3-UPDOWN: …` or `sshd[411]: …`).
    pub text: String,
}

/// Messages without a PRI count as user-level notices (RFC 3164 4.3.3).
const DEFAULT_PRI: u8 = 13;

/// Reads one datagram. Never fails: anything unrecognised is kept as text.
pub fn parse(datagram: &[u8]) -> Message {
    let whole = String::from_utf8_lossy(datagram);
    let whole = whole.trim_end_matches(['\r', '\n', '\0', ' ']);
    let (pri, rest) = match split_pri(whole) {
        Some((pri, rest)) => (pri, rest),
        None => (DEFAULT_PRI, whole),
    };
    let (hostname, text) = match rest.strip_prefix("1 ") {
        Some(rfc5424) => parse_5424(rfc5424),
        None => parse_3164(rest),
    };
    Message {
        facility: pri / 8,
        severity: Severity::from_code(pri % 8),
        hostname,
        text: text.trim().to_string(),
    }
}

/// `<34>rest` → (34, "rest"). The PRI is 1–3 digits and at most 191.
fn split_pri(message: &str) -> Option<(u8, &str)> {
    let inner = message.strip_prefix('<')?;
    let end = inner.find('>')?;
    let digits = &inner[..end];
    if digits.is_empty() || digits.len() > 3 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let pri: u16 = digits.parse().ok()?;
    (pri <= 191).then_some((pri as u8, &inner[end + 1..]))
}

/// After `<PRI>1 `: TIMESTAMP HOSTNAME APP-NAME PROCID MSGID SD [MSG].
fn parse_5424(message: &str) -> (Option<String>, String) {
    let mut rest = message;
    let mut fields = [""; 5];
    for field in &mut fields {
        let (value, after) = rest.split_once(' ').unwrap_or((rest, ""));
        *field = value;
        rest = after;
    }
    let [_timestamp, hostname, app, _procid, _msgid] = fields;
    let text = skip_structured_data(rest);
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let hostname = (hostname != "-" && !hostname.is_empty()).then(|| hostname.to_string());
    let text = if app == "-" || app.is_empty() {
        text.to_string()
    } else {
        format!("{app}: {text}")
    };
    (hostname, text)
}

/// Skips `-` or one or more `[id param="value" …]` elements and the space
/// after them.
fn skip_structured_data(message: &str) -> &str {
    if let Some(rest) = message.strip_prefix('-') {
        return rest.strip_prefix(' ').unwrap_or(rest);
    }
    let bytes = message.as_bytes();
    let mut i = 0;
    while bytes.get(i) == Some(&b'[') {
        let mut quoted = false;
        i += 1;
        while i < bytes.len() {
            match bytes[i] {
                b'\\' if quoted => i += 1,
                b'"' => quoted = !quoted,
                b']' if !quoted => break,
                _ => {}
            }
            i += 1;
        }
        i += 1;
    }
    let rest = message.get(i.min(message.len())..).unwrap_or("");
    rest.strip_prefix(' ').unwrap_or(rest)
}

/// The BSD format: `[TIMESTAMP ]HOSTNAME TAG: text`, plus Cisco IOS's
/// `seq: [host: ][*]Mmm dd hh:mm:ss.mmm[ TZ]: %FAC-SEV-MNEMONIC: text`.
fn parse_3164(message: &str) -> (Option<String>, String) {
    let mut rest = strip_sequence_number(message);
    let mut hostname = None;

    // Cisco's `logging origin-id`: `host: *Mar  1 …`.
    if let Some((first, after)) = rest.split_once(": ")
        && looks_like_hostname(first)
        && starts_with_timestamp(after)
    {
        hostname = Some(first.to_string());
        rest = after;
    }

    if let Some(after) = strip_timestamp(rest) {
        rest = after;
        if hostname.is_none()
            && let Some((first, after)) = rest.split_once(' ')
            && looks_like_hostname(first)
            && !after.is_empty()
        {
            hostname = Some(first.to_string());
            rest = after;
        }
    }
    (hostname, rest.to_string())
}

/// Cisco numbers its messages: `52: …`.
fn strip_sequence_number(message: &str) -> &str {
    match message.split_once(": ") {
        Some((number, rest))
            if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) =>
        {
            rest
        }
        _ => message,
    }
}

/// A host name or address as a device writes it: no colon, brackets,
/// percent sign or space.
fn looks_like_hostname(token: &str) -> bool {
    !token.is_empty()
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'))
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn starts_with_timestamp(message: &str) -> bool {
    strip_timestamp(message).is_some()
}

/// Strips `Mmm dd hh:mm:ss` with Cisco's extras: a leading `*` or `.` (clock
/// not set or not synchronised), milliseconds, a time zone and a closing
/// colon. Returns what follows, or `None` if there is no timestamp.
fn strip_timestamp(message: &str) -> Option<&str> {
    let message = message.trim_start_matches(['*', '.']);
    let month = message.get(..3)?;
    if !MONTHS.contains(&month) || message.as_bytes().get(3) != Some(&b' ') {
        return None;
    }
    // Day: " 1" or "01" or "1", then a space.
    let after_month = message[4..].trim_start_matches(' ');
    let (day, after_day) = after_month.split_once(' ')?;
    if day.is_empty() || day.len() > 2 || !day.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // Time: hh:mm:ss, maybe .mmm.
    let time_end = after_day
        .find(|c: char| !(c.is_ascii_digit() || c == ':' || c == '.'))
        .unwrap_or(after_day.len());
    let time = &after_day[..time_end];
    if time.len() < 8 || time.as_bytes()[2] != b':' || time.as_bytes()[5] != b':' {
        return None;
    }
    let mut rest = &after_day[time_end..];
    if let Some(cisco) = rest.strip_prefix(':') {
        // `00:12:34.567: %LINK…`
        return Some(cisco.trim_start());
    }
    if let Some((zone, after)) = rest.trim_start().split_once(": ")
        && !zone.is_empty()
        && zone.bytes().all(|b| b.is_ascii_uppercase())
    {
        // `00:12:34.567 UTC: %LINK…`
        rest = after;
        return Some(rest.trim_start());
    }
    Some(rest.trim_start())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(text: &str) -> Message {
        parse(text.as_bytes())
    }

    #[test]
    fn reads_rfc_3164_with_a_hostname() {
        let m =
            message("<34>Oct 11 22:14:15 mymachine su: 'su root' failed for lonvick on /dev/pts/8");
        assert_eq!(m.facility, 4);
        assert_eq!(m.severity, Severity::Critical);
        assert_eq!(m.hostname.as_deref(), Some("mymachine"));
        assert_eq!(m.text, "su: 'su root' failed for lonvick on /dev/pts/8");
    }

    #[test]
    fn a_tag_right_after_the_timestamp_is_not_a_hostname() {
        let m = message("<13>Feb  5 17:32:18 sshd[411]: Accepted publickey");
        assert_eq!(m.hostname, None);
        assert_eq!(m.text, "sshd[411]: Accepted publickey");
        assert_eq!(m.severity, Severity::Notice);
    }

    #[test]
    fn reads_rfc_5424_with_structured_data() {
        let m = message(
            "<165>1 2003-10-11T22:14:15.003Z mymachine.example.com evntslog - ID47 \
             [exampleSDID@32473 iut=\"3\" eventSource=\"App]lication\" eventID=\"1011\"] \
             \u{feff}An application event log entry",
        );
        assert_eq!(m.facility, 20);
        assert_eq!(m.severity, Severity::Notice);
        assert_eq!(m.hostname.as_deref(), Some("mymachine.example.com"));
        assert_eq!(m.text, "evntslog: An application event log entry");
    }

    #[test]
    fn reads_rfc_5424_with_nothing_but_a_message() {
        let m = message("<14>1 - - - - - - hello");
        assert_eq!(m.facility, 1);
        assert_eq!(m.severity, Severity::Info);
        assert_eq!(m.hostname, None);
        assert_eq!(m.text, "hello");
    }

    #[test]
    fn reads_cisco_ios_without_a_hostname() {
        let m = message(
            "<187>52: *Mar  1 00:12:34.567: %LINK-3-UPDOWN: Interface Gi1/0/12, changed state to down\n",
        );
        assert_eq!(m.facility, 23);
        assert_eq!(m.severity, Severity::Error);
        assert_eq!(m.hostname, None);
        assert_eq!(
            m.text,
            "%LINK-3-UPDOWN: Interface Gi1/0/12, changed state to down"
        );
    }

    #[test]
    fn reads_cisco_ios_with_its_origin_id() {
        let m = message(
            "<189>53: core-sw-01: Mar  1 00:12:35.001 UTC: %LINEPROTO-5-UPDOWN: Line protocol on Gi1/0/12 down",
        );
        assert_eq!(m.severity, Severity::Notice);
        assert_eq!(m.hostname.as_deref(), Some("core-sw-01"));
        assert_eq!(
            m.text,
            "%LINEPROTO-5-UPDOWN: Line protocol on Gi1/0/12 down"
        );
    }

    #[test]
    fn reads_cisco_ios_without_timestamps() {
        let m = message("<190>12: %SYS-6-LOGGINGHOST_STARTSTOP: Logging to host 192.168.50.1");
        assert_eq!(m.severity, Severity::Info);
        assert_eq!(m.hostname, None);
        assert_eq!(
            m.text,
            "%SYS-6-LOGGINGHOST_STARTSTOP: Logging to host 192.168.50.1"
        );
    }

    #[test]
    fn a_message_without_a_pri_is_a_user_notice() {
        let m = message("just some text\0");
        assert_eq!(m.facility, 1);
        assert_eq!(m.severity, Severity::Notice);
        assert_eq!(m.hostname, None);
        assert_eq!(m.text, "just some text");
    }

    #[test]
    fn a_pri_out_of_range_is_kept_as_text() {
        let m = message("<999>boom");
        assert_eq!(m.severity, Severity::Notice);
        assert_eq!(m.text, "<999>boom");
    }

    #[test]
    fn bytes_that_are_not_utf8_are_replaced() {
        let m = parse(b"<11>bad \xff byte");
        assert_eq!(m.severity, Severity::Error);
        assert_eq!(m.text, "bad \u{fffd} byte");
    }
}
