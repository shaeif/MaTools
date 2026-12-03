//! Network adapters through IP Helper's `GetAdaptersAddresses`.

use std::io;
use std::net::Ipv4Addr;

use windows::Win32::Foundation::{
    ERROR_BUFFER_OVERFLOW, ERROR_MORE_DATA, ERROR_NO_DATA, ERROR_SUCCESS,
};
use windows::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_MULTICAST,
    GetAdaptersAddresses, IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL, IP_ADAPTER_ADDRESSES_LH,
    IP_ADAPTER_DHCP_ENABLED,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN, SOCKET_ADDRESS};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::{HSTRING, PWSTR};

use super::WindowsHost;
use crate::Adapters;
use crate::adapters::{Adapter, Ipv4Interface, LinkStatus};

impl Adapters for WindowsHost {
    fn adapters(&self) -> io::Result<Vec<Adapter>> {
        let buffer = adapter_addresses()?;
        let mut adapters = Vec::new();
        let mut next = buffer.first().map_or(std::ptr::null(), |first| {
            first as *const IP_ADAPTER_ADDRESSES_LH
        });
        while !next.is_null() {
            // SAFETY: the list lives in `buffer`, which outlives this loop.
            let raw = unsafe { &*next };
            next = raw.Next;
            if raw.IfType == IF_TYPE_SOFTWARE_LOOPBACK || raw.IfType == IF_TYPE_TUNNEL {
                continue;
            }
            adapters.push(adapter(raw));
        }
        Ok(adapters)
    }
}

/// Fills a buffer with Windows' adapter list, growing it until it fits.
/// The buffer is typed so the structures Windows writes in it are aligned.
fn adapter_addresses() -> io::Result<Box<[IP_ADAPTER_ADDRESSES_LH]>> {
    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST;
    let mut size: u32 = 16 * 1024;
    for _ in 0..4 {
        let count = (size as usize).div_ceil(size_of::<IP_ADAPTER_ADDRESSES_LH>());
        let mut buffer: Box<[IP_ADAPTER_ADDRESSES_LH]> =
            vec![IP_ADAPTER_ADDRESSES_LH::default(); count].into_boxed_slice();
        size = (count * size_of::<IP_ADAPTER_ADDRESSES_LH>()) as u32;
        // SAFETY: `buffer` is `size` bytes and aligned for the structures.
        let result = unsafe {
            GetAdaptersAddresses(
                u32::from(AF_INET.0),
                flags,
                None,
                Some(buffer.as_mut_ptr()),
                &mut size,
            )
        };
        match result {
            r if r == ERROR_SUCCESS.0 => return Ok(buffer),
            r if r == ERROR_NO_DATA.0 => return Ok(Box::new([])),
            r if r == ERROR_BUFFER_OVERFLOW.0 => continue,
            r => return Err(io::Error::from_raw_os_error(r as i32)),
        }
    }
    Err(io::Error::other("the adapter list kept growing"))
}

fn adapter(raw: &IP_ADAPTER_ADDRESSES_LH) -> Adapter {
    // SAFETY: Windows fills every pointer read below, or leaves it null.
    let id = unsafe { raw.AdapterName.to_string() }.unwrap_or_default();
    let status = if raw.OperStatus == IfOperStatusUp {
        LinkStatus::Up
    } else {
        LinkStatus::Down
    };
    let mac_bytes = &raw.PhysicalAddress[..(raw.PhysicalAddressLength as usize).min(8)];
    // SAFETY: the flags union is always a plain `u32`.
    let flags = unsafe { raw.Anonymous2.Flags };

    let mut addresses = Vec::new();
    let mut unicast = raw.FirstUnicastAddress;
    while !unicast.is_null() {
        let entry = unsafe { &*unicast };
        if let Some(address) = ipv4(&entry.Address) {
            addresses.push(Ipv4Interface {
                address,
                prefix: entry.OnLinkPrefixLength,
            });
        }
        unicast = entry.Next;
    }

    let mut gateway = None;
    let mut gateway_entry = raw.FirstGatewayAddress;
    while gateway.is_none() && !gateway_entry.is_null() {
        let entry = unsafe { &*gateway_entry };
        gateway = ipv4(&entry.Address);
        gateway_entry = entry.Next;
    }

    let mut dns = Vec::new();
    let mut dns_entry = raw.FirstDnsServerAddress;
    while !dns_entry.is_null() {
        let entry = unsafe { &*dns_entry };
        dns.extend(ipv4(&entry.Address));
        dns_entry = entry.Next;
    }

    Adapter {
        dns_automatic: !has_typed_dns(&id),
        id,
        name: wide(raw.FriendlyName),
        description: wide(raw.Description),
        status,
        // Windows reports `u64::MAX` when it doesn't know.
        speed_bps: (status == LinkStatus::Up
            && raw.TransmitLinkSpeed != 0
            && raw.TransmitLinkSpeed != u64::MAX)
            .then_some(raw.TransmitLinkSpeed),
        mac: (!mac_bytes.is_empty()).then(|| {
            mac_bytes
                .iter()
                .map(|b| format!("{b:02X}"))
                .collect::<Vec<_>>()
                .join("-")
        }),
        dhcp: flags & IP_ADAPTER_DHCP_ENABLED != 0,
        addresses,
        gateway,
        dns,
    }
}

fn wide(text: PWSTR) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: Windows gives a nul-terminated string or null.
    unsafe { text.to_string() }.unwrap_or_default()
}

fn ipv4(address: &SOCKET_ADDRESS) -> Option<Ipv4Addr> {
    if address.lpSockaddr.is_null() || (address.iSockaddrLength as usize) < size_of::<SOCKADDR_IN>()
    {
        return None;
    }
    // SAFETY: checked non-null and long enough for an IPv4 socket address.
    let socket = unsafe { &*(address.lpSockaddr as *const SOCKADDR_IN) };
    if socket.sin_family != AF_INET {
        return None;
    }
    let octets = unsafe { socket.sin_addr.S_un.S_addr }.to_ne_bytes();
    Some(Ipv4Addr::from(octets))
}

/// Whether DNS servers were typed in for the adapter, rather than coming
/// from DHCP. Windows keeps typed-in servers in the adapter's `NameServer`
/// value; it is empty when they are automatic.
fn has_typed_dns(adapter_id: &str) -> bool {
    let key = HSTRING::from(format!(
        r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\{adapter_id}"
    ));
    // A list of a few addresses; one that doesn't fit is certainly not empty.
    let mut data = [0u16; 512];
    let mut size = size_of_val(&data) as u32;
    // SAFETY: `data` is `size` bytes.
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &key,
            &HSTRING::from("NameServer"),
            RRF_RT_REG_SZ,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if result == ERROR_MORE_DATA {
        return true;
    }
    result == ERROR_SUCCESS
        && data
            .iter()
            .take_while(|&&c| c != 0)
            .any(|&c| !char::from_u32(u32::from(c)).is_some_and(char::is_whitespace))
}
