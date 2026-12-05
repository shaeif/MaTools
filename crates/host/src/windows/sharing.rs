//! Internet Sharing through Windows' ICS COM interface
//! (`INetSharingManager`), and the ARP table through `GetIpNetTable2`.

use std::io;
use std::net::Ipv4Addr;

use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIpNetTable2, MIB_IPNET_TABLE2};
use windows::Win32::NetworkManagement::WindowsFirewall::{
    ICSSHARINGTYPE_PRIVATE, ICSSHARINGTYPE_PUBLIC, INetConnection, INetSharingConfiguration,
    INetSharingManager, NetSharingManager,
};
use windows::Win32::Networking::WinSock::{AF_INET, NlnsIncomplete, NlnsUnreachable};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Ole::IEnumVARIANT;
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, REG_SZ, RegSetKeyValueW};
use windows::Win32::System::Variant::{VARIANT, VT_DISPATCH, VT_UNKNOWN, VariantClear};
use windows::core::{HSTRING, IUnknown, Interface};

use super::WindowsHost;
use crate::Sharing;
use crate::sharing::SharingStatus;

impl Sharing for WindowsHost {
    fn sharing_status(&self) -> io::Result<SharingStatus> {
        let _com = Com::init();
        status().map_err(io_error)
    }

    fn share(&self, from: &str, to: &str, address: Ipv4Addr) -> io::Result<()> {
        let _com = Com::init();
        scope_address(address)?;
        share(from, to)
    }

    fn stop_sharing(&self) -> io::Result<()> {
        let _com = Com::init();
        stop().map_err(io_error)
    }

    fn ipv4_neighbors(&self, adapter_id: &str) -> io::Result<Vec<Ipv4Addr>> {
        let index = super::adapters::find(adapter_id)?.index;
        let mut table: *mut MIB_IPNET_TABLE2 = std::ptr::null_mut();
        // SAFETY: Windows allocates the table; it is freed below.
        let result = unsafe { GetIpNetTable2(AF_INET, &mut table) };
        if result.0 != 0 {
            return Err(io::Error::from_raw_os_error(result.0 as i32));
        }
        // SAFETY: the table holds `NumEntries` rows after its header.
        let rows = unsafe {
            std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize)
        };
        let mut found = Vec::new();
        for row in rows {
            if row.InterfaceIndex != index
                || row.PhysicalAddressLength != 6
                || row.State == NlnsUnreachable
                || row.State == NlnsIncomplete
            {
                continue;
            }
            // SAFETY: AF_INET rows hold the IPv4 form of the union.
            let address =
                Ipv4Addr::from(unsafe { row.Address.Ipv4.sin_addr.S_un.S_addr }.to_ne_bytes());
            let mac = &row.PhysicalAddress[..6];
            let group = mac[0] & 1 == 1;
            if !group && mac != [0; 6] && !address.is_broadcast() && !address.is_multicast() {
                found.push(address);
            }
        }
        // SAFETY: allocated by GetIpNetTable2 above.
        unsafe { FreeMibTable(table as *const _) };
        Ok(found)
    }
}

fn status() -> windows::core::Result<SharingStatus> {
    let manager = manager()?;
    let mut status = SharingStatus::default();
    for (id, config) in connections(&manager)? {
        unsafe {
            if !config.SharingEnabled()?.as_bool() {
                continue;
            }
            if config.SharingConnectionType()? == ICSSHARINGTYPE_PUBLIC {
                status.from = Some(id);
            } else {
                status.to = Some(id);
            }
        }
    }
    Ok(status)
}

/// Tells ICS which address to give the shared-to adapter: it reads
/// `ScopeAddress` (and falls back to `ScopeAddressBackup`) when sharing
/// starts.
fn scope_address(address: Ipv4Addr) -> io::Result<()> {
    let key = HSTRING::from(r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters");
    let text: Vec<u16> = address.to_string().encode_utf16().chain([0]).collect();
    for name in ["ScopeAddress", "ScopeAddressBackup"] {
        // SAFETY: `text` is a NUL-terminated UTF-16 string that outlives the
        // call, and its size is given in bytes.
        let result = unsafe {
            RegSetKeyValueW(
                HKEY_LOCAL_MACHINE,
                &key,
                &HSTRING::from(name),
                REG_SZ.0,
                Some(text.as_ptr().cast()),
                (text.len() * size_of::<u16>()) as u32,
            )
        };
        if result.is_err() {
            return Err(io::Error::from_raw_os_error(result.0 as i32));
        }
    }
    Ok(())
}

fn share(from: &str, to: &str) -> io::Result<()> {
    let manager = manager().map_err(io_error)?;
    let all = connections(&manager).map_err(io_error)?;
    let find = |wanted: &str| {
        all.iter()
            .find(|(id, _)| id.eq_ignore_ascii_case(wanted))
            .map(|(_, config)| config.clone())
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, format!("no connection {wanted}"))
            })
    };
    let (public, private) = (find(from)?, find(to)?);
    let enable = || -> windows::core::Result<()> {
        for (_, config) in &all {
            unsafe {
                if config.SharingEnabled()?.as_bool() {
                    config.DisableSharing()?;
                }
            }
        }
        unsafe {
            public.EnableSharing(ICSSHARINGTYPE_PUBLIC)?;
            if let Err(error) = private.EnableSharing(ICSSHARINGTYPE_PRIVATE) {
                let _ = public.DisableSharing();
                return Err(error);
            }
        }
        Ok(())
    };
    enable().map_err(io_error)
}

fn stop() -> windows::core::Result<()> {
    for (_, config) in connections(&manager()?)? {
        unsafe {
            if config.SharingEnabled()?.as_bool() {
                config.DisableSharing()?;
            }
        }
    }
    Ok(())
}

/// A COM error as an I/O error whose kind says what went wrong (access
/// denied is [`io::ErrorKind::PermissionDenied`]).
fn io_error(error: windows::core::Error) -> io::Error {
    let code = error.code().0 as u32;
    if code >> 16 == 0x8007 {
        io::Error::from_raw_os_error((code & 0xFFFF) as i32)
    } else {
        io::Error::other(error)
    }
}

/// COM for the current thread, released when dropped.
struct Com(bool);

impl Com {
    fn init() -> Self {
        Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn manager() -> windows::core::Result<INetSharingManager> {
    unsafe { CoCreateInstance(&NetSharingManager, None, CLSCTX_ALL) }
}

/// Every network connection, by adapter id (`{GUID}`), with its sharing
/// configuration.
fn connections(
    manager: &INetSharingManager,
) -> windows::core::Result<Vec<(String, INetSharingConfiguration)>> {
    let mut found = Vec::new();
    unsafe {
        let every: IEnumVARIANT = manager.EnumEveryConnection()?._NewEnum()?.cast()?;
        loop {
            let mut item = [VARIANT::default()];
            let mut fetched = 0u32;
            every.Next(&mut item, &mut fetched).ok()?;
            if fetched == 0 {
                break;
            }
            let connection = as_connection(&item[0]);
            VariantClear(&mut item[0])?;
            let Some(connection) = connection? else {
                continue;
            };
            let id = manager
                .get_NetConnectionProps(&connection)?
                .Guid()?
                .to_string();
            let config = manager.get_INetSharingConfigurationForINetConnection(&connection)?;
            found.push((id, config));
        }
    }
    Ok(found)
}

fn as_connection(item: &VARIANT) -> windows::core::Result<Option<INetConnection>> {
    unsafe {
        let inner = &item.Anonymous.Anonymous;
        let unknown: Option<IUnknown> = if inner.vt == VT_UNKNOWN {
            inner.Anonymous.punkVal.as_ref().cloned()
        } else if inner.vt == VT_DISPATCH {
            inner
                .Anonymous
                .pdispVal
                .as_ref()
                .map(|d| d.cast())
                .transpose()?
        } else {
            None
        };
        unknown.map(|u| u.cast()).transpose()
    }
}
