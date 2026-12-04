//! iperf3's `--json-stream` output: one JSON event per line (`start`,
//! `interval`, `end`, `error`). Turned into what the Speed Test shows.

use serde_json::Value;

/// One line of iperf3 output, understood.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The test is connected and has begun.
    Started(Started),
    /// One second (or so) of the test.
    Interval(Interval),
    Ended(Summary),
    Error(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Started {
    /// The other end's address, as iperf3 printed it.
    pub remote: Option<String>,
    pub udp: bool,
    pub streams: u32,
    pub seconds: u32,
    /// The server sends (`-R`).
    pub reverse: bool,
    /// Seconds since 1970 when the test began.
    pub at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Interval {
    /// Seconds into the test at the end of this interval.
    pub end: f64,
    pub bits_per_second: f64,
    pub retransmits: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    /// What arrived at the receiving end, per second on average.
    pub bits_per_second: f64,
    /// Bytes the sending end sent.
    pub sent_bytes: Option<u64>,
    /// Data the sending end had to send again (TCP).
    pub retransmits: Option<u64>,
    /// Datagrams lost (UDP), in percent.
    pub lost_percent: Option<f64>,
    pub jitter_ms: Option<f64>,
}

/// Understands one line; `None` for anything that isn't an event.
pub fn parse_line(line: &str) -> Option<Event> {
    let value: Value = serde_json::from_str(line.trim()).ok()?;
    let data = value.get("data")?;
    match value.get("event")?.as_str()? {
        "start" => Some(Event::Started(started(data))),
        "interval" => interval(data).map(Event::Interval),
        "end" => summary(data).map(Event::Ended),
        "error" => Some(Event::Error(
            data.as_str()
                .map(str::to_string)
                .unwrap_or_else(|| data.to_string()),
        )),
        _ => None,
    }
}

fn started(data: &Value) -> Started {
    let test = &data["test_start"];
    Started {
        remote: data["connected"][0]["remote_host"]
            .as_str()
            .map(str::to_string),
        udp: test["protocol"].as_str() == Some("UDP"),
        streams: number(&test["num_streams"]).unwrap_or(1),
        seconds: number(&test["duration"]).unwrap_or(0),
        reverse: test["reverse"].as_u64().unwrap_or(0) != 0,
        at: data["timestamp"]["timesecs"].as_u64(),
    }
}

fn interval(data: &Value) -> Option<Interval> {
    let sum = &data["sum"];
    Some(Interval {
        end: sum["end"].as_f64()?,
        bits_per_second: sum["bits_per_second"].as_f64()?,
        retransmits: sum["retransmits"].as_u64(),
    })
}

fn summary(data: &Value) -> Option<Summary> {
    // TCP reports both ends; UDP's `sum` already has the receiver's loss
    // and jitter.
    let received = &data["sum_received"];
    let sent = &data["sum_sent"];
    let udp = &data["sum"];
    let bits_per_second = received["bits_per_second"]
        .as_f64()
        .or_else(|| udp["bits_per_second"].as_f64())?;
    Some(Summary {
        bits_per_second,
        sent_bytes: sent["bytes"].as_u64().or_else(|| udp["bytes"].as_u64()),
        retransmits: sent["retransmits"].as_u64(),
        lost_percent: udp["lost_percent"].as_f64(),
        jitter_ms: udp["jitter_ms"].as_f64(),
    })
}

fn number(value: &Value) -> Option<u32> {
    value.as_u64().and_then(|n| u32::try_from(n).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tcp_test_reads_start_seconds_and_end() {
        let start = r#"{"event":"start","data":{"connected":[{"socket":5,"local_host":"192.168.50.1","local_port":53004,"remote_host":"192.168.50.104","remote_port":5201}],"version":"iperf 3.22.1","timestamp":{"time":"Fri, 04 Dec 2026 09:00:00 GMT","timesecs":1796374800},"test_start":{"protocol":"TCP","num_streams":4,"blksize":131072,"omit":0,"duration":10,"bytes":0,"blocks":0,"reverse":0}}}"#;
        let second = r#"{"event":"interval","data":{"streams":[],"sum":{"start":0,"end":1.000123,"seconds":1.000123,"bytes":114032640,"bits_per_second":912148032.5,"retransmits":3,"omitted":false,"sender":true}}}"#;
        let end = r#"{"event":"end","data":{"streams":[],"sum_sent":{"start":0,"end":10.0,"seconds":10.0,"bytes":1177600000,"bits_per_second":942080000.0,"retransmits":12,"sender":true},"sum_received":{"start":0,"end":10.01,"seconds":10.01,"bytes":1175000000,"bits_per_second":940000000.0,"sender":true}}}"#;

        assert_eq!(
            parse_line(start),
            Some(Event::Started(Started {
                remote: Some("192.168.50.104".into()),
                udp: false,
                streams: 4,
                seconds: 10,
                reverse: false,
                at: Some(1_796_374_800),
            }))
        );
        assert_eq!(
            parse_line(second),
            Some(Event::Interval(Interval {
                end: 1.000123,
                bits_per_second: 912_148_032.5,
                retransmits: Some(3),
            }))
        );
        assert_eq!(
            parse_line(end),
            Some(Event::Ended(Summary {
                bits_per_second: 940_000_000.0,
                sent_bytes: Some(1_177_600_000),
                retransmits: Some(12),
                lost_percent: None,
                jitter_ms: None,
            }))
        );
    }

    #[test]
    fn a_udp_test_reports_loss_and_jitter() {
        let end = r#"{"event":"end","data":{"streams":[],"sum":{"start":0,"end":10,"seconds":10,"bytes":131072000,"bits_per_second":104857600,"jitter_ms":0.042,"lost_packets":12,"packets":90000,"lost_percent":0.0133,"sender":true}}}"#;
        assert_eq!(
            parse_line(end),
            Some(Event::Ended(Summary {
                bits_per_second: 104_857_600.0,
                sent_bytes: Some(131_072_000),
                retransmits: None,
                lost_percent: Some(0.0133),
                jitter_ms: Some(0.042),
            }))
        );
    }

    #[test]
    fn errors_and_other_lines() {
        assert_eq!(
            parse_line(
                r#"{"event":"error","data":"unable to connect to server - server may not be running: Connection refused"}"#
            ),
            Some(Event::Error(
                "unable to connect to server - server may not be running: Connection refused"
                    .into()
            ))
        );
        assert_eq!(parse_line("Server listening on 5201"), None);
        assert_eq!(
            parse_line(r#"{"event":"server_output_json","data":{}}"#),
            None
        );
    }
}
