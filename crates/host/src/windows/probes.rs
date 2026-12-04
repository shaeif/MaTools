//! Probes: echo through IP Helper's `IcmpSendEcho2` / `Icmp6SendEcho2` (no
//! raw sockets, so no administrator rights needed), TCP connect through
//! Tokio, learned MAC addresses through `GetIpNetTable2`, reverse DNS
//! through `GetNameInfoW`, and web pages through WinHTTP (Windows' own TLS).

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
use windows::Win32::Networking::WinHttp::{
    SECURITY_FLAG_IGNORE_CERT_CN_INVALID, SECURITY_FLAG_IGNORE_CERT_DATE_INVALID,
    SECURITY_FLAG_IGNORE_CERT_WRONG_USAGE, SECURITY_FLAG_IGNORE_UNKNOWN_CA,
    WINHTTP_ACCESS_TYPE_NO_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS,
    WINHTTP_OPTION_SECURITY_FLAGS, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen,
    WinHttpOpenRequest, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetOption, WinHttpSetTimeouts,
};
use windows::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, AF_UNSPEC, GetNameInfoW, IN_ADDR, NI_MAXHOST, NI_NAMEREQD, NlnsIncomplete,
    NlnsUnreachable, SIO_TCP_INITIAL_RTO, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6, SOCKET,
    TCP_INITIAL_RTO_NO_SYN_RETRANSMISSIONS, TCP_INITIAL_RTO_PARAMETERS, WSADATA, WSAIoctl,
    WSAStartup, socklen_t,
};
use windows::core::{HSTRING, PCWSTR};

use super::WindowsHost;
use crate::Probes;
use crate::probes::{Connect, Echo, EchoOptions, UdpAnswer};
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
            let socket = if to.is_ipv4() {
                tokio::net::TcpSocket::new_v4()?
            } else {
                tokio::net::TcpSocket::new_v6()?
            };
            no_syn_retries(&socket);
            Ok(
                match tokio::time::timeout(timeout, socket.connect(to)).await {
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

    fn probe_udp<'a>(
        &'a self,
        to: SocketAddr,
        payload: &'a [u8],
        timeout: Duration,
    ) -> BoxFuture<'a, io::Result<UdpAnswer>> {
        Box::pin(async move {
            let local = if to.is_ipv4() {
                SocketAddr::from(([0, 0, 0, 0], 0))
            } else {
                SocketAddr::from(([0u16; 8], 0))
            };
            let socket = tokio::net::UdpSocket::bind(local).await?;
            socket.connect(to).await?;
            socket.send(payload).await?;
            let mut buffer = vec![0; 4096];
            Ok(
                match tokio::time::timeout(timeout, socket.recv(&mut buffer)).await {
                    Ok(Ok(length)) => {
                        buffer.truncate(length);
                        UdpAnswer::Reply(buffer)
                    }
                    // Windows reports an ICMP "port unreachable" as a reset
                    // on the next receive.
                    Ok(Err(error))
                        if matches!(
                            error.kind(),
                            io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionRefused
                        ) =>
                    {
                        UdpAnswer::Unreachable
                    }
                    Ok(Err(error)) => return Err(error),
                    Err(_) => UdpAnswer::NoAnswer,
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

    fn resolve<'a>(&'a self, name: &'a str) -> BoxFuture<'a, io::Result<Vec<IpAddr>>> {
        Box::pin(async move {
            let found: Vec<IpAddr> = tokio::net::lookup_host((name, 0))
                .await
                .map_err(|error| io::Error::new(io::ErrorKind::NotFound, error))?
                .map(|address| address.ip())
                .collect();
            if found.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("no such host {name}"),
                ));
            }
            Ok(found)
        })
    }

    fn reverse_dns(&self, address: IpAddr) -> BoxFuture<'_, io::Result<Option<String>>> {
        Box::pin(async move {
            tokio::task::spawn_blocking(move || reverse_dns(address))
                .await
                .map_err(io::Error::other)?
        })
    }

    fn web_page(
        &self,
        to: SocketAddr,
        secure: bool,
        timeout: Duration,
    ) -> BoxFuture<'_, io::Result<Vec<u8>>> {
        Box::pin(async move {
            tokio::task::spawn_blocking(move || web_page(to, secure, timeout))
                .await
                .map_err(io::Error::other)?
        })
    }
}

/// Reverse DNS through Windows' resolver (call off the runtime).
fn reverse_dns(address: IpAddr) -> io::Result<Option<String>> {
    winsock_started();
    let mut name = vec![0u16; NI_MAXHOST as usize];
    let result = match address {
        IpAddr::V4(v4) => {
            let raw = SOCKADDR_IN {
                sin_family: AF_INET,
                sin_addr: IN_ADDR {
                    S_un: windows::Win32::Networking::WinSock::IN_ADDR_0 {
                        S_addr: u32::from_ne_bytes(v4.octets()),
                    },
                },
                ..Default::default()
            };
            // SAFETY: `raw` is a whole SOCKADDR_IN; `name` is writable.
            unsafe {
                GetNameInfoW(
                    (&raw as *const SOCKADDR_IN).cast::<SOCKADDR>(),
                    socklen_t(size_of::<SOCKADDR_IN>() as i32),
                    Some(&mut name),
                    None,
                    NI_NAMEREQD as i32,
                )
            }
        }
        IpAddr::V6(v6) => {
            let mut raw = SOCKADDR_IN6 {
                sin6_family: AF_INET6,
                ..Default::default()
            };
            raw.sin6_addr.u.Byte = v6.octets();
            // SAFETY: as above.
            unsafe {
                GetNameInfoW(
                    (&raw as *const SOCKADDR_IN6).cast::<SOCKADDR>(),
                    socklen_t(size_of::<SOCKADDR_IN6>() as i32),
                    Some(&mut name),
                    None,
                    NI_NAMEREQD as i32,
                )
            }
        }
    };
    if result != 0 {
        // No name (WSAHOST_NOT_FOUND, WSANO_DATA, a DNS failure…).
        return Ok(None);
    }
    let length = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    let name = String::from_utf16_lossy(&name[..length]);
    Ok((!name.is_empty() && name.parse::<IpAddr>().is_err()).then_some(name))
}

/// Winsock must be started once before `GetNameInfoW`.
fn winsock_started() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let mut data = WSADATA::default();
        // SAFETY: `data` is writable; never cleaned up (lives as long as
        // the process).
        unsafe { WSAStartup(0x0202, &mut data) };
    });
}

/// A WinHTTP handle, closed when dropped.
struct Internet(*mut core::ffi::c_void);

impl Internet {
    fn new(handle: *mut core::ffi::c_void) -> io::Result<Self> {
        if handle.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(Internet(handle))
        }
    }
}

impl Drop for Internet {
    fn drop(&mut self) {
        // SAFETY: opened by WinHttpOpen / Connect / OpenRequest.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// `GET /` on `to` (call off the runtime).
fn web_page(to: SocketAddr, secure: bool, timeout: Duration) -> io::Result<Vec<u8>> {
    let millis = timeout.as_millis().clamp(1, i32::MAX as u128) as i32;
    let host = HSTRING::from(match to.ip() {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => format!("[{v6}]"),
    });
    // SAFETY: plain WinHTTP calls on handles kept alive by `Internet`;
    // the buffers outlive each call.
    unsafe {
        let session = Internet::new(WinHttpOpen(
            &HSTRING::from("MaTools"),
            WINHTTP_ACCESS_TYPE_NO_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, millis, millis, millis, millis).map_err(io::Error::other)?;
        let connection = Internet::new(WinHttpConnect(session.0, &host, to.port(), 0))?;
        let request = Internet::new(WinHttpOpenRequest(
            connection.0,
            &HSTRING::from("GET"),
            &HSTRING::from("/"),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            if secure {
                WINHTTP_FLAG_SECURE
            } else {
                WINHTTP_OPEN_REQUEST_FLAGS(0)
            },
        ))?;
        // Devices use certificates of their own making.
        let ignore = (SECURITY_FLAG_IGNORE_UNKNOWN_CA
            | SECURITY_FLAG_IGNORE_CERT_DATE_INVALID
            | SECURITY_FLAG_IGNORE_CERT_CN_INVALID
            | SECURITY_FLAG_IGNORE_CERT_WRONG_USAGE)
            .to_ne_bytes();
        let _ = WinHttpSetOption(
            Some(request.0),
            WINHTTP_OPTION_SECURITY_FLAGS,
            Some(&ignore),
        );
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(io::Error::other)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(io::Error::other)?;
        let mut page = Vec::new();
        let mut buffer = vec![0u8; 16 * 1024];
        while page.len() < crate::probes::WEB_PAGE_LIMIT {
            let mut read = 0u32;
            WinHttpReadData(
                request.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut read,
            )
            .map_err(io::Error::other)?;
            if read == 0 {
                break;
            }
            page.extend_from_slice(&buffer[..read as usize]);
        }
        page.truncate(crate::probes::WEB_PAGE_LIMIT);
        Ok(page)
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

/// Asks Windows to send a connect's SYN once. Otherwise it answers a
/// refusal (RST) by trying again for about two seconds before saying the
/// port is closed, and a closed port looks like a silent one. Best effort:
/// without it, connects still work, just slower to refuse.
fn no_syn_retries(socket: &tokio::net::TcpSocket) {
    use std::os::windows::io::AsRawSocket;
    let parameters = TCP_INITIAL_RTO_PARAMETERS {
        Rtt: 0,
        MaxSynRetransmissions: TCP_INITIAL_RTO_NO_SYN_RETRANSMISSIONS as u8,
    };
    let mut returned = 0u32;
    // SAFETY: the socket is open; the parameters outlive the call, which
    // doesn't use overlapped I/O.
    unsafe {
        WSAIoctl(
            SOCKET(socket.as_raw_socket() as usize),
            SIO_TCP_INITIAL_RTO,
            Some(&parameters as *const _ as *const core::ffi::c_void),
            size_of::<TCP_INITIAL_RTO_PARAMETERS>() as u32,
            None,
            0,
            &mut returned,
            None,
            None,
        );
    }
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
    async fn a_listening_port_is_open_and_a_closed_one_refuses_at_once() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let open = listener.local_addr().unwrap();
        let host = WindowsHost::new();

        let answer = host
            .connect_tcp(open, Duration::from_secs(2))
            .await
            .unwrap();
        drop(listener);
        // Windows would retry a refused connect for about 2 s.
        let closed = host
            .connect_tcp(open, Duration::from_millis(1500))
            .await
            .unwrap();

        assert!(matches!(answer, Connect::Open { .. }), "{answer:?}");
        assert_eq!(closed, Connect::Refused);
    }

    #[tokio::test]
    async fn a_web_page_is_read() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let to = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 1024];
            let _ = stream.read(&mut request).unwrap();
            stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 31\r\nConnection: close\r\n\r\n<title>Switch admin</title>\r\n\r\n",
                )
                .unwrap();
        });

        let page = WindowsHost::new()
            .web_page(to, false, Duration::from_secs(5))
            .await
            .unwrap();
        server.join().unwrap();

        assert_eq!(page, b"<title>Switch admin</title>\r\n\r\n");
    }

    #[tokio::test]
    async fn an_address_without_a_name_is_not_an_error() {
        WindowsHost::new()
            .reverse_dns(IpAddr::from([192, 0, 2, 1]))
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn localhost_resolves_and_a_made_up_name_does_not() {
        let host = WindowsHost::new();

        let found = host.resolve("localhost").await.unwrap();
        let missing = host.resolve("no-such-host.invalid").await.unwrap_err();

        assert!(found.iter().any(|a| a.is_loopback()), "{found:?}");
        assert_eq!(missing.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn an_unknown_neighbor_has_no_mac() {
        let mac = WindowsHost::new()
            .neighbor_mac(IpAddr::from([203, 0, 113, 254]))
            .unwrap();

        assert_eq!(mac, None);
    }
}
