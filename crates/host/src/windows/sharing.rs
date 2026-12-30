//! Internet Sharing through Windows' ICS COM interface
//! (`INetSharingManager`), and the ARP table through `GetIpNetTable2`.
//!
//! That interface needs administrator rights, also to read. Without them
//! (the Store version, ADR 0007) the status comes from WMI, where Windows
//! keeps the same setting readable, and changes go through Windows' prompt.

use std::io;
use std::net::Ipv4Addr;

use windows::Win32::Foundation::ERROR_TIMEOUT;
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIpNetTable2, MIB_IPNET_TABLE2};
use windows::Win32::NetworkManagement::WindowsFirewall::{
    ICSSHARINGTYPE_PRIVATE, ICSSHARINGTYPE_PUBLIC, INetConnection, INetSharingConfiguration,
    INetSharingManager, NetSharingManager,
};
use windows::Win32::Networking::WinSock::{AF_INET, NlnsIncomplete, NlnsUnreachable};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoSetProxyBlanket,
    CoUninitialize, EOAC_NONE, RPC_C_AUTHN_LEVEL_PKT_PRIVACY, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Ole::IEnumVARIANT;
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, REG_SZ, RegSetKeyValueW};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::{
    VARIANT, VT_BOOL, VT_BSTR, VT_DISPATCH, VT_UNKNOWN, VariantClear,
};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY,
    WBEM_S_TIMEDOUT, WbemLocator,
};
use windows::core::{BSTR, HSTRING, IUnknown, Interface, PCWSTR, w};

use super::{WindowsHost, adapters, elevated};
use crate::adapters::Ipv4Settings;
use crate::elevation::{Script, quote};
use crate::sharing::SharingStatus;
use crate::{Adapters, Sharing};

impl Sharing for WindowsHost {
    fn sharing_status(&self) -> io::Result<SharingStatus> {
        let _com = Com::init();
        if self.asks {
            return status_for_users().map_err(io_error);
        }
        status().map_err(io_error)
    }

    fn share(&self, from: &str, to: &str, address: Ipv4Addr) -> io::Result<()> {
        if self.asks {
            return elevated::run(&share_script(from, to, address));
        }
        let _com = Com::init();
        scope_address(address)?;
        share(from, to)
    }

    fn stop_sharing(&self, give_back: Option<(&str, &Ipv4Settings)>) -> io::Result<()> {
        if self.asks {
            let (script, prepared) = stop_script(give_back);
            elevated::run(&script)?;
            return prepared;
        }
        {
            let _com = Com::init();
            stop().map_err(io_error)?;
        }
        give_back.map_or(Ok(()), |(adapter, settings)| {
            self.set_ipv4(adapter, settings)
        })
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

/// Where Windows keeps which connections share, readable by every user.
const HOME_NETWORKING: &str = r"ROOT\Microsoft\HomeNet";
/// How long one answer from WMI may take.
const WMI_TIMEOUT_MS: i32 = 10_000;

fn status_for_users() -> windows::core::Result<SharingStatus> {
    let mut status = SharingStatus::default();
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_ALL)?;
        let none = BSTR::new();
        let server = locator.ConnectServer(
            &BSTR::from(HOME_NETWORKING),
            &none,
            &none,
            &none,
            0,
            &none,
            None,
        )?;
        let as_the_user = |proxy: &IUnknown| {
            CoSetProxyBlanket(
                proxy,
                RPC_C_AUTHN_WINNT,
                RPC_C_AUTHZ_NONE,
                PCWSTR::null(),
                RPC_C_AUTHN_LEVEL_PKT_PRIVACY,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )
        };
        as_the_user(&server.cast()?)?;
        let rows = server.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from("SELECT * FROM HNet_ConnectionProperties"),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        )?;
        as_the_user(&rows.cast()?)?;
        loop {
            let mut row = [None];
            let mut fetched = 0u32;
            let answer = rows.Next(WMI_TIMEOUT_MS, &mut row, &mut fetched);
            answer.ok()?;
            if answer.0 == WBEM_S_TIMEDOUT.0 {
                // No answer is not "off".
                return Err(ERROR_TIMEOUT.to_hresult().into());
            }
            let Some(row) = row[0].take() else {
                break;
            };
            let Some(id) = text(&row, w!("Connection"))?.as_deref().and_then(guid_in) else {
                continue;
            };
            if flag(&row, w!("IsIcsPublic"))? {
                status.from = Some(id);
            } else if flag(&row, w!("IsIcsPrivate"))? {
                status.to = Some(id);
            }
        }
    }
    Ok(status)
}

/// The adapter id in a reference to a connection,
/// `...HNet_Connection.Guid="{...}"`.
fn guid_in(reference: &str) -> Option<String> {
    let start = reference.rfind('{')?;
    let length = reference[start..].find('}')?;
    Some(reference[start..=start + length].to_owned())
}

fn text(row: &IWbemClassObject, property: PCWSTR) -> windows::core::Result<Option<String>> {
    with_property(row, property, |value| unsafe {
        let inner = &value.Anonymous.Anonymous;
        (inner.vt == VT_BSTR).then(|| inner.Anonymous.bstrVal.to_string())
    })
}

fn flag(row: &IWbemClassObject, property: PCWSTR) -> windows::core::Result<bool> {
    with_property(row, property, |value| unsafe {
        let inner = &value.Anonymous.Anonymous;
        inner.vt == VT_BOOL && inner.Anonymous.boolVal.as_bool()
    })
}

fn with_property<T>(
    row: &IWbemClassObject,
    property: PCWSTR,
    read: impl FnOnce(&VARIANT) -> T,
) -> windows::core::Result<T> {
    let mut value = VARIANT::default();
    // SAFETY: Windows fills `value`, which is cleared once read.
    unsafe {
        row.Get(property, 0, &mut value, None, None)?;
        let result = read(&value);
        VariantClear(&mut value)?;
        Ok(result)
    }
}

// The same changes as PowerShell, for when Windows asks first.

/// `$m`, the sharing manager, by the class id of [`NetSharingManager`].
const MANAGER: &str = "$m=[Activator]::CreateInstance([Type]::GetTypeFromCLSID(\
                       [Guid]'5C63C1AD-3956-4FF8-8486-40034758315B'))";

fn share_script(from: &str, to: &str, address: Ipv4Addr) -> Script {
    let address = quote(&address.to_string());
    let mut script = Script::new();
    script.step(
        "setting the address to share on",
        format!(
            "$k=[Microsoft.Win32.Registry]::LocalMachine.OpenSubKey(\
             'SYSTEM\\CurrentControlSet\\Services\\SharedAccess\\Parameters',$true);\
             $k.SetValue('ScopeAddress',{address});\
             $k.SetValue('ScopeAddressBackup',{address});$k.Close()"
        ),
    );
    script.step(
        "finding the two connections",
        format!(
            "{MANAGER};$p=$null;$q=$null;$all=@();\
             foreach($c in $m.EnumEveryConnection){{\
             $g=$m.NetConnectionProps.Invoke($c).Guid;\
             $x=$m.INetSharingConfigurationForINetConnection.Invoke($c);$all+=$x;\
             if($g -eq {}){{$p=$x}};if($g -eq {}){{$q=$x}}}};\
             if($null -eq $p -or $null -eq $q){{throw 'no connection'}}",
            quote(from),
            quote(to)
        ),
    );
    script.step(
        "turning sharing on",
        "foreach($x in $all){if($x.SharingEnabled){$x.DisableSharing()}};\
         $p.EnableSharing(0);try{$q.EnableSharing(1)}catch{$p.DisableSharing();throw}",
    );
    script
}

/// Ends sharing and gives the adapter its settings back. An adapter that is
/// gone (unplugged) must not keep sharing on: then the script only ends it,
/// and the error is there to report afterwards.
fn stop_script(give_back: Option<(&str, &Ipv4Settings)>) -> (Script, io::Result<()>) {
    let mut script = Script::new();
    script.step(
        "turning sharing off",
        format!(
            "{MANAGER};foreach($c in $m.EnumEveryConnection){{\
             $x=$m.INetSharingConfigurationForINetConnection.Invoke($c);\
             if($x.SharingEnabled){{$x.DisableSharing()}}}}"
        ),
    );
    let prepared = give_back.map_or(Ok(()), |(adapter, settings)| {
        adapters::give_back_steps(&mut script, adapter, settings)
    });
    (script, prepared)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::{AddressSettings, DnsSettings, Ipv4Interface};

    #[test]
    fn the_adapter_id_is_found_in_a_reference_to_a_connection() {
        assert_eq!(
            guid_in(r#"\\PC\root\Microsoft\HomeNet:HNet_Connection.Guid="{AB-1}""#).as_deref(),
            Some("{AB-1}")
        );
        assert_eq!(guid_in("HNet_Connection"), None);
        assert_eq!(guid_in("{never closed"), None);
    }

    #[test]
    fn the_status_can_be_read_without_administrator_rights() {
        WindowsHost::asking().sharing_status().unwrap();
    }

    #[test]
    fn the_scripts_are_valid_powershell() {
        let any = WindowsHost::new().adapters().unwrap();
        let settings = [
            Ipv4Settings {
                address: AddressSettings::Dhcp,
                dns: DnsSettings::Automatic,
            },
            Ipv4Settings {
                address: AddressSettings::Static {
                    address: Ipv4Interface {
                        address: Ipv4Addr::new(192, 0, 2, 1),
                        prefix: 24,
                    },
                    gateway: None,
                },
                dns: DnsSettings::Manual(vec![Ipv4Addr::new(192, 0, 2, 53)]),
            },
        ];
        let mut scripts = vec![
            share_script("{A}", "{B}", Ipv4Addr::new(192, 0, 2, 1)),
            stop_script(None).0,
        ];
        if let Some(adapter) = any.first() {
            for settings in &settings {
                let (script, prepared) = stop_script(Some((&adapter.id, settings)));
                prepared.unwrap();
                scripts.push(script);
            }
        }
        for script in scripts {
            // Parsed only, not run.
            let mut parsed = Script::new();
            parsed.step(
                "parsing",
                format!("$null=[ScriptBlock]::Create({})", quote(&script.source())),
            );
            elevated::run_directly(&parsed).unwrap();
        }
    }

    #[test]
    fn an_adapter_that_is_gone_does_not_keep_sharing_on() {
        let settings = Ipv4Settings {
            address: AddressSettings::Dhcp,
            dns: DnsSettings::Automatic,
        };
        let (script, prepared) = stop_script(Some(("{GONE}", &settings)));
        assert!(script.source().contains("DisableSharing"));
        assert_eq!(prepared.unwrap_err().kind(), io::ErrorKind::NotFound);
    }

    /// Set MATOOLS_TEST_SHARE_FROM and MATOOLS_TEST_SHARE_TO to adapter ids.
    #[test]
    #[ignore = "changes this PC through Windows' prompt: run by hand"]
    fn sharing_turns_on_and_off_through_the_prompt() {
        let from = std::env::var("MATOOLS_TEST_SHARE_FROM").unwrap();
        let to = std::env::var("MATOOLS_TEST_SHARE_TO").unwrap();
        let host = WindowsHost::asking();
        let find = || {
            let all = host.adapters().unwrap();
            all.into_iter().find(|a| a.id == to).unwrap()
        };
        assert_eq!(
            host.sharing_status().unwrap(),
            SharingStatus::default(),
            "sharing is in use on this PC"
        );
        let before = find();
        let settings = Ipv4Settings {
            address: match before.addresses.first() {
                Some(address) if !before.dhcp => AddressSettings::Static {
                    address: *address,
                    gateway: before.gateway,
                },
                _ => AddressSettings::Dhcp,
            },
            dns: if before.dns_automatic {
                DnsSettings::Automatic
            } else {
                DnsSettings::Manual(before.dns.clone())
            },
        };

        let shared = host.share(&from, &to, crate::sharing::SHARED_ADDRESS);
        let on = host.sharing_status();
        let stopped = host.stop_sharing(Some((&to, &settings)));
        let off = host.sharing_status();

        shared.unwrap();
        stopped.unwrap();
        let on = on.unwrap();
        assert!(on.from.unwrap().eq_ignore_ascii_case(&from));
        assert!(on.to.unwrap().eq_ignore_ascii_case(&to));
        assert_eq!(off.unwrap(), SharingStatus::default());
        let after = find();
        assert_eq!(after.dhcp, before.dhcp);
        assert_eq!(after.dns_automatic, before.dns_automatic);
    }
}
