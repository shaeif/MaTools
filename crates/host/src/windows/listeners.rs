use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_INSUFFICIENT_BUFFER, ERROR_MORE_DATA, NO_ERROR,
};
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, GetExtendedUdpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID,
    MIB_UDP6ROW_OWNER_PID, MIB_UDPROW_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER, UDP_TABLE_OWNER_PID,
};
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Services::{
    CloseServiceHandle, ENUM_SERVICE_STATUS_PROCESSW, EnumServicesStatusExW, OpenSCManagerW,
    SC_ENUM_PROCESS_INFO, SC_MANAGER_ENUMERATE_SERVICE, SERVICE_ACTIVE, SERVICE_WIN32,
};
use windows::core::PCWSTR;

use super::WindowsHost;
use crate::Listeners;
use crate::listeners::{Listener, Protocol};

impl Listeners for WindowsHost {
    fn listening(&self) -> io::Result<Vec<Listener>> {
        let mut found: Vec<(Protocol, IpAddr, u16, u32)> = Vec::new();
        for row in table::<MIB_TCPROW_OWNER_PID>(Kind::Tcp, AF_INET.0 as u32)? {
            found.push((
                Protocol::Tcp,
                v4(row.dwLocalAddr),
                port(row.dwLocalPort),
                row.dwOwningPid,
            ));
        }
        for row in table::<MIB_TCP6ROW_OWNER_PID>(Kind::Tcp, AF_INET6.0 as u32)? {
            found.push((
                Protocol::Tcp,
                IpAddr::V6(Ipv6Addr::from(row.ucLocalAddr)),
                port(row.dwLocalPort),
                row.dwOwningPid,
            ));
        }
        for row in table::<MIB_UDPROW_OWNER_PID>(Kind::Udp, AF_INET.0 as u32)? {
            found.push((
                Protocol::Udp,
                v4(row.dwLocalAddr),
                port(row.dwLocalPort),
                row.dwOwningPid,
            ));
        }
        for row in table::<MIB_UDP6ROW_OWNER_PID>(Kind::Udp, AF_INET6.0 as u32)? {
            found.push((
                Protocol::Udp,
                IpAddr::V6(Ipv6Addr::from(row.ucLocalAddr)),
                port(row.dwLocalPort),
                row.dwOwningPid,
            ));
        }
        let programs = programs();
        let services = services();
        Ok(found
            .into_iter()
            .map(|(protocol, address, port, pid)| Listener {
                protocol,
                address,
                port,
                pid,
                program: programs.get(&pid).cloned(),
                services: services.get(&pid).cloned().unwrap_or_default(),
            })
            .collect())
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Tcp,
    Udp,
}

/// The address stored in network byte order.
fn v4(address: u32) -> IpAddr {
    IpAddr::V4(Ipv4Addr::from(u32::from_be(address)))
}

/// The port stored in network byte order in the low 16 bits.
fn port(port: u32) -> u16 {
    u16::from_be(port as u16)
}

/// The rows of one owner-PID table: a count, then `Row`s.
fn table<Row: Copy>(kind: Kind, family: u32) -> io::Result<Vec<Row>> {
    let mut size = 0u32;
    let mut buffer: Vec<u64> = Vec::new();
    for _ in 0..4 {
        let pointer = (!buffer.is_empty()).then(|| buffer.as_mut_ptr().cast());
        // SAFETY: `buffer` holds `size` bytes (or is not passed); Windows
        // writes at most that and says how much it needs.
        let result = unsafe {
            match kind {
                Kind::Tcp => GetExtendedTcpTable(
                    pointer,
                    &mut size,
                    false,
                    family,
                    TCP_TABLE_OWNER_PID_LISTENER,
                    0,
                ),
                Kind::Udp => {
                    GetExtendedUdpTable(pointer, &mut size, false, family, UDP_TABLE_OWNER_PID, 0)
                }
            }
        };
        if result == NO_ERROR.0 && !buffer.is_empty() {
            // SAFETY: the table starts with its row count; the rows follow,
            // aligned as a `Row` after the 4-byte count.
            unsafe {
                let base = buffer.as_ptr().cast::<u8>();
                let count = base.cast::<u32>().read() as usize;
                let rows = base.add(align_of::<Row>().max(4)).cast::<Row>();
                return Ok((0..count).map(|i| rows.add(i).read_unaligned()).collect());
            }
        }
        if result != ERROR_INSUFFICIENT_BUFFER.0
            && result != ERROR_MORE_DATA.0
            && result != NO_ERROR.0
        {
            return Err(io::Error::from_raw_os_error(result as i32));
        }
        buffer = vec![0u64; (size as usize).div_ceil(8) + 1];
    }
    Err(io::Error::other("the port table kept growing"))
}

/// Program file names by process ID.
fn programs() -> HashMap<u32, String> {
    let mut names = HashMap::new();
    // SAFETY: the snapshot handle is closed below; entries are read into a
    // struct sized as Windows expects.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return names;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            let end = entry
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(entry.szExeFile.len());
            names.insert(
                entry.th32ProcessID,
                String::from_utf16_lossy(&entry.szExeFile[..end]),
            );
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    names.entry(4).or_insert_with(|| "System".into());
    names
}

/// The display names of running services by process ID.
fn services() -> HashMap<u32, Vec<String>> {
    let mut by_pid: HashMap<u32, Vec<String>> = HashMap::new();
    // SAFETY: the manager handle is closed below; the buffer is sized as
    // Windows asks and holds the entries and the strings they point to.
    unsafe {
        let Ok(manager) =
            OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_ENUMERATE_SERVICE)
        else {
            return by_pid;
        };
        let mut needed = 0u32;
        let mut count = 0u32;
        let _ = EnumServicesStatusExW(
            manager,
            SC_ENUM_PROCESS_INFO,
            SERVICE_WIN32,
            SERVICE_ACTIVE,
            None,
            &mut needed,
            &mut count,
            None,
            PCWSTR::null(),
        );
        let mut buffer = vec![0u64; (needed as usize).div_ceil(8) + 1];
        let bytes =
            std::slice::from_raw_parts_mut(buffer.as_mut_ptr().cast::<u8>(), buffer.len() * 8);
        if EnumServicesStatusExW(
            manager,
            SC_ENUM_PROCESS_INFO,
            SERVICE_WIN32,
            SERVICE_ACTIVE,
            Some(bytes),
            &mut needed,
            &mut count,
            None,
            PCWSTR::null(),
        )
        .is_ok()
        {
            let entries = std::slice::from_raw_parts(
                buffer.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(),
                count as usize,
            );
            for entry in entries {
                let pid = entry.ServiceStatusProcess.dwProcessId;
                if let Ok(name) = entry.lpDisplayName.to_string() {
                    by_pid.entry(pid).or_default().push(name);
                }
            }
        }
        let _ = CloseServiceHandle(manager);
    }
    by_pid
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listening_socket_is_found_with_its_program() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let udp = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let udp_port = udp.local_addr().unwrap().port();

        let found = WindowsHost::new().listening().unwrap();

        let tcp = found
            .iter()
            .find(|l| l.protocol == Protocol::Tcp && l.port == port)
            .expect("the TCP listener");
        assert_eq!(tcp.address, IpAddr::from([127, 0, 0, 1]));
        assert_eq!(tcp.pid, std::process::id());
        assert!(tcp.program.as_deref().is_some_and(|p| p.ends_with(".exe")));
        assert!(
            found
                .iter()
                .any(|l| l.protocol == Protocol::Udp && l.port == udp_port)
        );
    }
}
