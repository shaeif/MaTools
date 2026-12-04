//! Hosts File: reads the entries, and saves the technician's changes by
//! editing only the lines concerned (see `matools_netlogic::hosts`). Each
//! save backs the file up first and can flush Windows' DNS cache after.
//!
//! A file that isn't UTF-8 is read and written back as Windows-1252-ish
//! single bytes, so nothing in it is lost.

use std::collections::HashSet;
use std::io;

use matools_host::hosts_file::BACKUP_NAME;
use matools_netlogic::hosts::{Entry, HostsText, valid_name};
use matools_protocol::ErrorReply;
use matools_protocol::hosts::{HostsEntry, HostsState, SaveReply, SaveRequest};

use super::ip_config::blocking;
use crate::Service;

pub(crate) async fn state(service: &Service) -> Result<HostsState, ErrorReply> {
    let bytes = read(service).await?;
    Ok(describe(&bytes))
}

pub(crate) async fn save(service: &Service, request: SaveRequest) -> Result<SaveReply, ErrorReply> {
    let before = read(service).await?;
    if version(&before) != request.version {
        return Err(ErrorReply {
            code: "changed_on_disk".into(),
            detail: "the hosts file changed since it was read".into(),
        });
    }
    let (text, utf8) = decode(&before);
    let mut hosts = HostsText::parse(&text);

    let mut kept = HashSet::new();
    for entry in &request.entries {
        match entry.line {
            Some(line) => {
                if hosts.entry_at(line).is_none() {
                    return Err(ErrorReply {
                        code: "unknown_entry".into(),
                        detail: format!("line {line} is not an entry"),
                    });
                }
                hosts.set_enabled(line, entry.enabled);
                kept.insert(line);
            }
            None => check(entry)?,
        }
    }
    let removed: Vec<usize> = hosts
        .entries()
        .into_iter()
        .map(|(line, _)| line)
        .filter(|line| !kept.contains(line))
        .collect();
    hosts.remove(&removed);
    for entry in request.entries.iter().filter(|e| e.line.is_none()) {
        hosts.add(&Entry {
            enabled: entry.enabled,
            address: entry.address,
            names: entry.names.clone(),
            comment: entry.comment.clone(),
        });
    }
    let after = encode(&hosts.to_text(), utf8, &before);

    let host = service.host_handle();
    let backup = before.clone();
    let written = after.clone();
    blocking(move || {
        host.back_up_hosts(&backup)?;
        host.write_hosts(&written)
    })
    .await
    .map_err(|error| ErrorReply {
        code: if error.kind() == io::ErrorKind::PermissionDenied {
            "not_allowed".into()
        } else {
            "write_failed".into()
        },
        detail: error.to_string(),
    })?;
    tracing::info!(
        added = request.entries.iter().filter(|e| e.line.is_none()).count(),
        removed = removed.len(),
        "saved the hosts file"
    );

    let dns_flushed = if request.flush_dns {
        let host = service.host_handle();
        Some(blocking(move || host.flush_dns()).await.is_ok())
    } else {
        None
    };
    Ok(SaveReply {
        state: describe(&after),
        backup: BACKUP_NAME.into(),
        dns_flushed,
    })
}

async fn read(service: &Service) -> Result<Vec<u8>, ErrorReply> {
    let host = service.host_handle();
    blocking(move || host.read_hosts())
        .await
        .map_err(|error| ErrorReply {
            code: "read_failed".into(),
            detail: error.to_string(),
        })
}

fn check(entry: &HostsEntry) -> Result<(), ErrorReply> {
    if entry.names.is_empty() {
        return Err(ErrorReply {
            code: "invalid_name".into(),
            detail: "an entry needs a host name".into(),
        });
    }
    if let Some(name) = entry.names.iter().find(|n| !valid_name(n)) {
        return Err(ErrorReply {
            code: "invalid_name".into(),
            detail: format!("{name:?} is not a host name"),
        });
    }
    if entry
        .comment
        .as_deref()
        .is_some_and(|c| c.contains(['\r', '\n']))
    {
        return Err(ErrorReply {
            code: "invalid_comment".into(),
            detail: "a comment must fit on one line".into(),
        });
    }
    Ok(())
}

fn describe(bytes: &[u8]) -> HostsState {
    let (text, _) = decode(bytes);
    HostsState {
        version: version(bytes),
        entries: HostsText::parse(&text)
            .entries()
            .into_iter()
            .map(|(line, entry)| HostsEntry {
                line: Some(line),
                enabled: entry.enabled,
                address: entry.address,
                names: entry.names,
                comment: entry.comment,
            })
            .collect(),
    }
}

/// The text, and whether it was UTF-8 (a UTF-8 byte order mark is dropped
/// here and put back by [`encode`]).
fn decode(bytes: &[u8]) -> (String, bool) {
    let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(body) {
        Ok(text) => (text.to_string(), true),
        Err(_) => (body.iter().map(|&b| char::from(b)).collect(), false),
    }
}

fn encode(text: &str, utf8: bool, original: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    if original.starts_with(b"\xEF\xBB\xBF") {
        bytes.extend_from_slice(b"\xEF\xBB\xBF");
    }
    if utf8 {
        bytes.extend_from_slice(text.as_bytes());
    } else {
        // Every char came from one byte, and new entries are ASCII.
        bytes.extend(text.chars().map(|c| u8::try_from(c).unwrap_or(b'?')));
    }
    bytes
}

/// FNV-1a of the bytes, in hex: enough to notice the file changed.
fn version(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, &b| {
        (hash ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    format!("{hash:016x}")
}
