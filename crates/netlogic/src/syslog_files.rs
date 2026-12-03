//! Saving syslog messages to files: which file a message goes in (a new
//! file every day, hour or at a size), how a message is written, and which
//! old files are deleted.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// When a new file is started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rotation {
    /// `syslog-2026-12-03.log`
    Daily,
    /// `syslog-2026-12-03-16.log`
    Hourly,
    /// A new file, named by the time it starts (`syslog-2026-12-03-164207.log`),
    /// once the current one reaches this many bytes.
    Size(u64),
    /// Always `syslog.log`.
    Never,
}

/// A date and time on the PC's clock (local time).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl LocalTime {
    /// `time` (UTC) on a clock `utc_offset_seconds` ahead of UTC.
    pub fn at(time: SystemTime, utc_offset_seconds: i32) -> LocalTime {
        let utc = match time.duration_since(UNIX_EPOCH) {
            Ok(since) => since.as_secs() as i64,
            Err(before) => -(before.duration().as_secs() as i64),
        };
        let local = utc + i64::from(utc_offset_seconds);
        let days = local.div_euclid(86_400);
        let seconds = local.rem_euclid(86_400) as u32;
        let (year, month, day) = civil_from_days(days);
        LocalTime {
            year,
            month,
            day,
            hour: seconds / 3600,
            minute: seconds / 60 % 60,
            second: seconds % 60,
        }
    }
}

/// Year, month, day for days since 1970-01-01 (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
    (year, month, day)
}

/// Every file MaTools writes starts with this and ends in [`EXTENSION`].
pub const PREFIX: &str = "syslog";
pub const EXTENSION: &str = ".log";

/// The file a message received at `now` goes in, given the file being
/// written (`current`, with its size). `None` for `current` means none yet.
pub fn file_for(rotation: Rotation, now: LocalTime, current: Option<(&str, u64)>) -> String {
    let LocalTime {
        year,
        month,
        day,
        hour,
        minute,
        second,
    } = now;
    match rotation {
        Rotation::Daily => format!("{PREFIX}-{year:04}-{month:02}-{day:02}{EXTENSION}"),
        Rotation::Hourly => {
            format!("{PREFIX}-{year:04}-{month:02}-{day:02}-{hour:02}{EXTENSION}")
        }
        Rotation::Never => format!("{PREFIX}{EXTENSION}"),
        Rotation::Size(limit) => match current {
            Some((name, size)) if size < limit && is_size_file(name) => name.to_string(),
            _ => format!(
                "{PREFIX}-{year:04}-{month:02}-{day:02}-{hour:02}{minute:02}{second:02}{EXTENSION}"
            ),
        },
    }
}

/// `syslog-YYYY-MM-DD-HHMMSS.log`, as size rotation names files.
fn is_size_file(name: &str) -> bool {
    name.len() == PREFIX.len() + 18 + EXTENSION.len() && is_ours(name)
}

/// Whether MaTools wrote a file of this name.
pub fn is_ours(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with(PREFIX)
        && lower.ends_with(EXTENSION)
        && lower[PREFIX.len()..lower.len() - EXTENSION.len()]
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b'-')
}

/// One message as a line of a log file: time, sender, device, severity and
/// text, separated by tabs. Tabs and line breaks in the text become spaces.
pub fn line(received: LocalTime, from: &str, device: &str, severity: &str, text: &str) -> String {
    let LocalTime {
        year,
        month,
        day,
        hour,
        minute,
        second,
    } = received;
    let clean = |s: &str| s.replace(['\t', '\r', '\n'], " ");
    format!(
        "{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}\t{from}\t{}\t{severity}\t{}\r\n",
        clean(device),
        clean(text)
    )
}

/// Which of `files` (name and last change) to delete so only the last
/// `keep_days` days are kept. Only MaTools' own files are ever chosen, and
/// never `current`.
pub fn expired<'a>(
    files: &'a [(String, SystemTime)],
    keep_days: u32,
    now: SystemTime,
    current: Option<&str>,
) -> Vec<&'a str> {
    let keep = Duration::from_secs(u64::from(keep_days) * 86_400);
    let Some(oldest_kept) = now.checked_sub(keep) else {
        return Vec::new();
    };
    files
        .iter()
        .filter(|(name, changed)| {
            is_ours(name) && Some(name.as_str()) != current && *changed < oldest_kept
        })
        .map(|(name, _)| name.as_str())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-03 16:42:07 UTC.
    fn time() -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_796_316_127)
    }

    fn local(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> LocalTime {
        LocalTime {
            year,
            month,
            day,
            hour,
            minute,
            second,
        }
    }

    #[test]
    fn reads_the_local_date_and_time() {
        assert_eq!(LocalTime::at(time(), 0), local(2026, 12, 3, 16, 42, 7));
        assert_eq!(
            LocalTime::at(time(), 4 * 3600),
            local(2026, 12, 3, 20, 42, 7)
        );
        assert_eq!(
            LocalTime::at(time(), 8 * 3600),
            local(2026, 12, 4, 0, 42, 7),
            "past midnight"
        );
        assert_eq!(
            LocalTime::at(UNIX_EPOCH + Duration::from_secs(951_782_400), 0),
            local(2000, 2, 29, 0, 0, 0),
            "leap day"
        );
        assert_eq!(
            LocalTime::at(UNIX_EPOCH, -3600),
            local(1969, 12, 31, 23, 0, 0)
        );
    }

    #[test]
    fn names_a_file_per_day_or_hour() {
        let now = local(2026, 12, 3, 16, 42, 7);
        assert_eq!(
            file_for(Rotation::Daily, now, None),
            "syslog-2026-12-03.log"
        );
        assert_eq!(
            file_for(Rotation::Hourly, now, None),
            "syslog-2026-12-03-16.log"
        );
        assert_eq!(file_for(Rotation::Never, now, None), "syslog.log");
    }

    #[test]
    fn starts_a_new_file_at_the_size_limit() {
        let now = local(2026, 12, 3, 16, 42, 7);
        let limit = Rotation::Size(10_000_000);
        assert_eq!(
            file_for(limit, now, None),
            "syslog-2026-12-03-164207.log",
            "the first file"
        );
        assert_eq!(
            file_for(
                limit,
                now,
                Some(("syslog-2026-12-03-090000.log", 9_999_999))
            ),
            "syslog-2026-12-03-090000.log",
            "under the limit"
        );
        assert_eq!(
            file_for(
                limit,
                now,
                Some(("syslog-2026-12-03-090000.log", 10_000_000))
            ),
            "syslog-2026-12-03-164207.log",
            "at the limit"
        );
        assert_eq!(
            file_for(limit, now, Some(("syslog-2026-12-03.log", 5))),
            "syslog-2026-12-03-164207.log",
            "after switching from daily files"
        );
    }

    #[test]
    fn writes_a_message_as_one_tab_separated_line() {
        assert_eq!(
            line(
                local(2026, 12, 3, 16, 42, 7),
                "192.168.1.50",
                "core-sw-01",
                "error",
                "%LINK-3-UPDOWN:\tGi1/0/12\ndown"
            ),
            "2026-12-03 16:42:07\t192.168.1.50\tcore-sw-01\terror\t%LINK-3-UPDOWN: Gi1/0/12 down\r\n"
        );
    }

    #[test]
    fn deletes_only_its_own_files_older_than_the_period() {
        let day = Duration::from_secs(86_400);
        let now = time();
        let files = vec![
            ("syslog-2026-11-01.log".to_string(), now - day * 32),
            ("syslog-2026-11-20.log".to_string(), now - day * 13),
            ("notes.txt".to_string(), now - day * 90),
            ("syslog-backup.log".to_string(), now - day * 90),
            ("syslog.log".to_string(), now - day * 40),
        ];

        assert_eq!(
            expired(&files, 30, now, Some("syslog.log")),
            ["syslog-2026-11-01.log"]
        );
        assert_eq!(
            expired(&files, 7, now, None),
            [
                "syslog-2026-11-01.log",
                "syslog-2026-11-20.log",
                "syslog.log"
            ]
        );
    }
}
