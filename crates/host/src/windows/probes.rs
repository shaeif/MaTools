//! Probes: echo through IP Helper's `IcmpSendEcho2` / `Icmp6SendEcho2` (no
//! raw sockets, so no administrator rights needed), TCP connect through
//! Tokio, and learned MAC addresses through `GetIpNetTable2`.

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{GetLastError, HANDLE};
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetIpNetTable2, ICMP_ECHO_REPLY, ICMPV6_ECHO_REPLY_LH, IP_DEST_HOST_UNREACHABLE,
    IP_DEST_NET_UNREACHABLE, IP_DEST_PORT_UNREACHABLE, IP_DEST_PROHIBITED, IP_DEST_UNREACHABLE,
    IP_OPTION_INFORMATION, IP_REQ_TIMED_OUT, IP_SUCCESS, IP_TTL_EXPIRED_TRANSIT, Icmp6CreateFile,
    Icmp6SendEcho2, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho2, MIB_IPNET_TABLE2,
};
use windows::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, AF_UNSPEC, NlnsIncomplete, NlnsUnreachable, SOCKADDR_IN6,
};

use super::WindowsHost;
use crate::Probes;
use crate::probes::{Connect, Echo, EchoOptions};
use crate::sockets::BoxFuture;

impl Probes for WindowsHost {
    fn echo(&self, to: IpAddr, options: EchoOptions) -> BoxFuture<'_, io::Result<Echo>> {
        Box::pin(async move {
            tokio::task::spawn_blocking(move || echo(to, options))
                .await
                .map_err(io::Error::other)?
        })
    }

    fn connect_tcp(&self, to: SocketAddr, timeout: Duration) -> BoxFuture<'_, io::Result<Connect>> {
        Box::pin(async move {
            let started = Instant::now();
            Ok(
                match tokio::time::timeout(timeout, tokio::net::TcpStream::connect(to)).await {
                    Ok(Ok(_stream)) => Connect::Open {
                        time: started.elapsed(),
                    },
                    Ok(Err(error)) if error.kind() == io::ErrorKind::ConnectionRefused => {
                        Connect::Refused
                    }
                    Ok(Err(_)) | Err(_) => Connect::NoAnswer,
                },
            )
        })
    }

    fn neighbor_mac(&self, address: IpAddr) -> io::Result<Option<[u8; 6]>> {
        let mut table: *mut MIB_IPNET_TABLE2 = std::ptr::null_mut();
        // SAFETY: Windows allocates the table; it is freed below.
        let result = unsafe { GetIpNetTable2(AF_UNSPEC, &mut table) };
        if result.0 != 0 {
            return Err(io::Error::from_raw_os_error(result.0 as i32));
        }
        // SAFETY: the table holds `NumEntries` rows after its header.
        let rows = unsafe {
            std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize)
        };
        let mut found = None;
        for row in rows {
            // SAFETY: `si_family` says which form of the union is filled.
            let row_address = unsafe {
                match row.Address.si_family {
                    AF_INET => IpAddr::from(Ipv4Addr::from(
                        row.Address.Ipv4.sin_addr.S_un.S_addr.to_ne_bytes(),
                    )),
                    AF_INET6 => IpAddr::from(Ipv6Addr::from(row.Address.Ipv6.sin6_addr.u.Byte)),
                    _ => continue,
                }
            };
            if row_address != address
                || row.PhysicalAddressLength != 6
                || row.State == NlnsUnreachable
                || row.State == NlnsIncomplete
            {
                continue;
            }
            let mut mac = [0u8; 6];
            mac.copy_from_slice(&row.PhysicalAddress[..6]);
            if mac != [0; 6] && mac != [0xff; 6] {
                found = Some(mac);
                break;
            }
        }
        // SAFETY: allocated by GetIpNetTable2 above.
        unsafe { FreeMibTable(table as *const _) };
        Ok(found)
    }
}

/// One echo request, waiting for the answer (call off the runtime).
fn echo(to: IpAddr, options: EchoOptions) -> io::Result<Echo> {
    let data = vec![b'a'; usize::from(options.size)];
    let mut reply = vec![0u8; 256 + data.len()];
    let timeout = options.timeout.as_millis().clamp(1, u128::from(u32::MAX)) as u32;
    let ttl = IP_OPTION_INFORMATION {
        Ttl: options.ttl.unwrap_or(128),
        ..Default::default()
    };
    let started = Instant::now();
    let (count, handle) = match to {
        IpAddr::V4(v4) => {
            // SAFETY: closed below.
            let handle = unsafe { IcmpCreateFile() }.map_err(io::Error::other)?;
            // SAFETY: the buffers live until the call returns; no event or
            // APC, so the call waits.
            let count = unsafe {
                IcmpSendEcho2(
                    handle,
                    None,
                    None,
                    None,
                    u32::from_ne_bytes(v4.octets()),
                    data.as_ptr().cast(),
                    options.size,
                    Some(&ttl),
                    reply.as_mut_ptr().cast(),
                    reply.len() as u32,
                    timeout,
                )
            };
            (count, handle)
        }
        IpAddr::V6(v6) => {
            // SAFETY: closed below.
            let handle = unsafe { Icmp6CreateFile() }.map_err(io::Error::other)?;
            let source = SOCKADDR_IN6 {
                sin6_family: AF_INET6,
                ..Default::default()
            };
            let mut destination = SOCKADDR_IN6 {
                sin6_family: AF_INET6,
                ..Default::default()
            };
            destination.sin6_addr.u.Byte = v6.octets();
            // SAFETY: as above.
            let count = unsafe {
                Icmp6SendEcho2(
                    handle,
                    None,
                    None,
                    None,
                    &source,
                    &destination,
                    data.as_ptr().cast(),
                    options.size,
                    Some(&ttl),
                    reply.as_mut_ptr().cast(),
                    reply.len() as u32,
                    timeout,
                )
            };
            (count, handle)
        }
    };
    let error = if count == 0 {
        // SAFETY: read straight after the failing call.
        Some(unsafe { GetLastError() }.0)
    } else {
        None
    };
    close(handle);
    let elapsed = started.elapsed();
    let (status, from, time) = match error {
        Some(code) => (code, None, elapsed),
        None => match to {
            IpAddr::V4(_) => {
                // SAFETY: Windows wrote at least one reply into the buffer.
                let r =
                    unsafe { std::ptr::read_unaligned(reply.as_ptr().cast::<ICMP_ECHO_REPLY>()) };
                (
                    r.Status,
                    Some(IpAddr::from(Ipv4Addr::from(r.Address.to_ne_bytes()))),
                    Duration::from_millis(u64::from(r.RoundTripTime)),
                )
            }
            IpAddr::V6(_) => {
                // SAFETY: as above.
                let r = unsafe {
                    std::ptr::read_unaligned(reply.as_ptr().cast::<ICMPV6_ECHO_REPLY_LH>())
                };
                let mut bytes = [0u8; 16];
                let words = r.Address.sin6_addr;
                for (i, word) in words.iter().enumerate() {
                    bytes[i * 2..i * 2 + 2].copy_from_slice(&word.to_ne_bytes());
                }
                (
                    r.Status,
                    Some(IpAddr::from(Ipv6Addr::from(bytes))),
                    Duration::from_millis(u64::from(r.RoundTripTime)),
                )
            }
        },
    };
    Ok(match status {
        IP_SUCCESS => Echo::Reply {
            from: from.unwrap_or(to),
            time,
        },
        IP_TTL_EXPIRED_TRANSIT => match from {
            Some(from) => Echo::TtlExpired { from, time },
            None => Echo::NoAnswer,
        },
        IP_DEST_HOST_UNREACHABLE
        | IP_DEST_NET_UNREACHABLE
        | IP_DEST_PROHIBITED
        | IP_DEST_PORT_UNREACHABLE
        | IP_DEST_UNREACHABLE => Echo::Unreachable { from },
        IP_REQ_TIMED_OUT => Echo::NoAnswer,
        // Other IP_* statuses (general failure, bad route, …) all mean no
        // answer came; Win32 errors don't.
        code if (11000..11100).contains(&code) => Echo::NoAnswer,
        code => return Err(io::Error::from_raw_os_error(code as i32)),
    })
}

fn close(handle: HANDLE) {
    // SAFETY: opened by IcmpCreateFile / Icmp6CreateFile.
    let _ = unsafe { IcmpCloseHandle(handle) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn this_pc_answers_its_own_echo() {
        let echo = WindowsHost::new()
            .echo(IpAddr::from([127, 0, 0, 1]), EchoOptions::default())
            .await
            .unwrap();

        assert!(matches!(echo, Echo::Reply { .. }), "{echo:?}");
    }

    #[tokio::test]
    async fn a_listening_port_is_open_and_a_closed_one_is_not() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let open = listener.local_addr().unwrap();
        let host = WindowsHost::new();

        let answer = host
            .connect_tcp(open, Duration::from_secs(2))
            .await
            .unwrap();
        drop(listener);
        let closed = host
            .connect_tcp(open, Duration::from_millis(300))
            .await
            .unwrap();

        assert!(matches!(answer, Connect::Open { .. }), "{answer:?}");
        assert!(!matches!(closed, Connect::Open { .. }), "{closed:?}");
    }

    #[test]
    fn an_unknown_neighbor_has_no_mac() {
        let mac = WindowsHost::new()
            .neighbor_mac(IpAddr::from([203, 0, 113, 254]))
            .unwrap();

        assert_eq!(mac, None);
    }
}
