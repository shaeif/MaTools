//! The hosts file: its entries, edited without disturbing anything else.
//!
//! Every line is kept as written; only the lines of entries that are
//! switched, removed or added change. A disabled entry is an entry with `#`
//! straight in front of its address (`#10.0.0.5 old-server.lab`), so the
//! indented examples in Windows' own file (`#      102.54.94.97 ...`) stay
//! comments.

use std::net::IpAddr;

/// One `address names... # comment` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub enabled: bool,
    pub address: IpAddr,
    pub names: Vec<String>,
    pub comment: Option<String>,
}

/// A hosts file's lines, how they end, and whether the last one does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostsText {
    lines: Vec<String>,
    newline: &'static str,
    final_newline: bool,
}

impl HostsText {
    pub fn parse(text: &str) -> Self {
        let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let final_newline = text.ends_with('\n');
        let body = text.strip_suffix('\n').unwrap_or(text);
        let lines = if text.is_empty() {
            Vec::new()
        } else {
            body.split('\n')
                .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
                .collect()
        };
        HostsText {
            lines,
            newline,
            final_newline,
        }
    }

    /// The entries, with the index of the line each is on.
    pub fn entries(&self) -> Vec<(usize, Entry)> {
        self.lines
            .iter()
            .enumerate()
            .filter_map(|(i, line)| entry(line).map(|e| (i, e)))
            .collect()
    }

    /// The entry on line `index`, if that line is one.
    pub fn entry_at(&self, index: usize) -> Option<Entry> {
        self.lines.get(index).and_then(|l| entry(l))
    }

    /// Switches the entry on line `index` on or off. Other lines are
    /// ignored.
    pub fn set_enabled(&mut self, index: usize, enabled: bool) {
        let Some(current) = self.entry_at(index) else {
            return;
        };
        if current.enabled == enabled {
            return;
        }
        let line = &mut self.lines[index];
        *line = if enabled {
            let text = line.trim_start();
            text.strip_prefix('#').unwrap_or(text).to_string()
        } else {
            format!("#{}", line.trim_start())
        };
    }

    /// Removes the lines at `indexes` (entries the technician deleted).
    pub fn remove(&mut self, indexes: &[usize]) {
        let mut index = 0;
        self.lines.retain(|_| {
            let keep = !indexes.contains(&index);
            index += 1;
            keep
        });
    }

    /// Adds an entry at the end, as `address<TAB>names  # comment`.
    pub fn add(&mut self, entry: &Entry) {
        let mut line = format!(
            "{}{}\t{}",
            if entry.enabled { "" } else { "#" },
            entry.address,
            entry.names.join(" ")
        );
        if let Some(comment) = entry.comment.as_deref().filter(|c| !c.is_empty()) {
            line.push_str("\t# ");
            line.push_str(comment);
        }
        self.lines.push(line);
        self.final_newline = true;
    }

    /// The file's text: unchanged lines exactly as they were.
    pub fn to_text(&self) -> String {
        let mut text = self.lines.join(self.newline);
        if self.final_newline && !self.lines.is_empty() {
            text.push_str(self.newline);
        }
        text
    }
}

/// The entry on a line, if it is one.
fn entry(line: &str) -> Option<Entry> {
    let text = line.trim_start();
    let (enabled, text) = match text.strip_prefix('#') {
        // Only `#` right before the address marks a disabled entry.
        Some(rest) if rest.starts_with(|c: char| c.is_ascii_hexdigit() || c == ':') => {
            (false, rest)
        }
        Some(_) => return None,
        None => (true, text),
    };
    let (fields, comment) = match text.split_once('#') {
        Some((fields, comment)) => (fields, Some(comment.trim().to_string())),
        None => (text, None),
    };
    let mut fields = fields.split_whitespace();
    let address: IpAddr = fields.next()?.parse().ok()?;
    let names: Vec<String> = fields.map(str::to_string).collect();
    if names.is_empty() {
        return None;
    }
    Some(Entry {
        enabled,
        address,
        names,
        comment: comment.filter(|c| !c.is_empty()),
    })
}

/// Whether `name` can go in the hosts file: letters, digits, `-`, `_` and
/// dots between labels, at most 253 characters.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 253
        && name.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOWS: &str = "# Copyright (c) 1993-2009 Microsoft Corp.\r\n#\r\n#      102.54.94.97     rhino.acme.com          # source server\r\n\r\n192.168.50.20\tprinter.lab\t# office printer\r\n#10.0.0.5 old-server.lab # moved\r\n::1 localhost ip6-localhost\r\n";

    #[test]
    fn entries_are_found_and_examples_stay_comments() {
        let hosts = HostsText::parse(WINDOWS);

        let entries = hosts.entries();
        assert_eq!(
            entries,
            [
                (
                    4,
                    Entry {
                        enabled: true,
                        address: "192.168.50.20".parse().unwrap(),
                        names: vec!["printer.lab".into()],
                        comment: Some("office printer".into()),
                    }
                ),
                (
                    5,
                    Entry {
                        enabled: false,
                        address: "10.0.0.5".parse().unwrap(),
                        names: vec!["old-server.lab".into()],
                        comment: Some("moved".into()),
                    }
                ),
                (
                    6,
                    Entry {
                        enabled: true,
                        address: "::1".parse().unwrap(),
                        names: vec!["localhost".into(), "ip6-localhost".into()],
                        comment: None,
                    }
                ),
            ]
        );
    }

    #[test]
    fn an_untouched_file_comes_back_byte_for_byte() {
        assert_eq!(HostsText::parse(WINDOWS).to_text(), WINDOWS);
        let unix = "127.0.0.1 localhost\n# end";
        assert_eq!(HostsText::parse(unix).to_text(), unix);
        assert_eq!(HostsText::parse("").to_text(), "");
    }

    #[test]
    fn switching_an_entry_changes_only_its_line() {
        let mut hosts = HostsText::parse(WINDOWS);

        hosts.set_enabled(4, false);
        hosts.set_enabled(5, true);
        hosts.set_enabled(2, true); // the example: not an entry

        assert_eq!(
            hosts.to_text(),
            WINDOWS
                .replace("192.168.50.20\tprinter", "#192.168.50.20\tprinter")
                .replace("#10.0.0.5", "10.0.0.5")
        );
    }

    #[test]
    fn removing_and_adding_keep_the_rest() {
        let mut hosts = HostsText::parse(WINDOWS);

        hosts.remove(&[5]);
        hosts.add(&Entry {
            enabled: true,
            address: "192.168.50.3".parse().unwrap(),
            names: vec!["access-sw-02.lab".into()],
            comment: Some("new switch".into()),
        });

        assert_eq!(
            hosts.to_text(),
            WINDOWS.replace("#10.0.0.5 old-server.lab # moved\r\n", "")
                + "192.168.50.3\taccess-sw-02.lab\t# new switch\r\n"
        );
    }

    #[test]
    fn adding_to_a_file_without_a_final_newline_ends_the_last_line_first() {
        let mut hosts = HostsText::parse("127.0.0.1 localhost");
        hosts.add(&Entry {
            enabled: true,
            address: "10.0.0.1".parse().unwrap(),
            names: vec!["gw".into()],
            comment: None,
        });
        assert_eq!(hosts.to_text(), "127.0.0.1 localhost\n10.0.0.1\tgw\n");
    }

    #[test]
    fn names_are_checked() {
        assert!(valid_name("access-sw-02.lab"));
        assert!(valid_name("_ldap._tcp.lab"));
        assert!(!valid_name(""));
        assert!(!valid_name("two words"));
        assert!(!valid_name("a..b"));
        assert!(!valid_name("bad#name"));
    }
}
