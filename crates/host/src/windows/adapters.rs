//! Network adapters: read through IP Helper's `GetAdaptersAddresses`;
//! address and DNS changes through `netsh` (as Windows' own settings do);
//! lease renewal through `IpRenewAddress`; the in-use check through
//! `ResolveIpNetEntry2` (an ARP request on the adapter).

use std::io;
use std::net::Ipv4Addr;
use std::os::windows::process::CommandExt;
use std::process::Command;

use windows::Win32::Foundation::{
    ERROR_BAD_NET_NAME, ERROR_BUFFER_OVERFLOW, ERROR_INSUFFICIENT_BUFFER, ERROR_MORE_DATA,
    ERROR_NO_DATA, ERROR_SUCCESS,
};
use windows::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_MULTICAST,
    GetAdaptersAddresses, GetIfEntry2, GetInterfaceInfo, IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL,
    IP_ADAPTER_ADDRESSES_LH, IP_ADAPTER_DHCP_ENABLED, IP_ADAPTER_INDEX_MAP, IP_INTERFACE_INFO,
    IpReleaseAddress, IpRenewAddress, MIB_IF_ROW2, MIB_IPNET_ROW2, ResolveIpNetEntry2,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::{
    AF_INET, IN_ADDR, IN_ADDR_0, IpPrefixOriginManual, NlnsIncomplete, NlnsUnreachable,
    SOCKADDR_IN, SOCKADDR_INET, SOCKET_ADDRESS,
};
use windows::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, REG_DWORD, RRF_RT_REG_SZ, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{HSTRING, PWSTR};

use super::{WindowsHost, elevated};
use crate::Adapters;
use crate::adapters::{
    Adapter, AddressSettings, ByteCounters, DnsSettings, Ipv4Interface, Ipv4Settings, LinkStatus,
};
use crate::elevation::{Script, quote, system_program};

impl Adapters for WindowsHost {
    fn adapters(&self) -> io::Result<Vec<Adapter>> {
        let mut adapters = Vec::new();
        for_each_adapter(|raw| adapters.push(adapter(raw)))?;
        Ok(adapters)
    }

    fn set_ipv4(&self, adapter_id: &str, settings: &Ipv4Settings) -> io::Result<()> {
        let found = find(adapter_id)?;
        let manual = if found.dhcp {
            manual_addresses(adapter_id)?
        } else {
            Vec::new()
        };
        let fixed = matches!(settings.address, AddressSettings::Static { .. });
        let address = address_commands(&found, &manual, settings.address);
        let dns = dns_commands(&found, &settings.dns);
        if self.asks {
            let mut script = Script::new();
            netsh_steps(&mut script, &address);
            if fixed {
                script.step("turning DHCP off", dhcp_off_step(adapter_id));
            }
            netsh_steps(&mut script, &dns);
            elevated::run(&script)?;
            if fixed && !dhcp_went_off(adapter_id)? {
                return Err(kept_dhcp());
            }
            return Ok(());
        }
        address.iter().try_for_each(|command| netsh(command))?;
        // With no link, netsh saves the address but leaves DHCP on, so the
        // adapter ends up with both. Set-NetIPInterface says it worked but
        // changes nothing then; only TCP/IP's own setting does, which it
        // picks up at once.
        if fixed && find(adapter_id)?.dhcp {
            dhcp_off(adapter_id)?;
            if !dhcp_went_off(adapter_id)? {
                return Err(kept_dhcp());
            }
        }
        dns.iter().try_for_each(|command| netsh(command))
    }

    fn add_ipv4_address(&self, adapter_id: &str, address: Ipv4Interface) -> io::Result<()> {
        let found = find(adapter_id)?;
        let mask = matools_netlogic::subnet::mask_from_prefix(address.prefix);
        self.netsh(&[command(&[
            "add",
            "address",
            &format!("name={}", found.index),
            &format!("address={}", address.address),
            &format!("mask={mask}"),
        ])])
    }

    fn remove_ipv4_address(&self, adapter_id: &str, address: Ipv4Addr) -> io::Result<()> {
        self.remove_ipv4_addresses(adapter_id, &[address])
    }

    fn remove_ipv4_addresses(&self, adapter_id: &str, addresses: &[Ipv4Addr]) -> io::Result<()> {
        let found = find(adapter_id)?;
        let commands: Vec<_> = addresses
            .iter()
            .map(|address| delete_address(found.index, *address))
            .collect();
        self.netsh(&commands)
    }

    fn release_lease(&self, adapter_id: &str) -> io::Result<()> {
        if self.asks {
            return lease_script(adapter_id, &["ReleaseDHCPLease"]);
        }
        let entry = interface_entry(adapter_id)?;
        // SAFETY: `entry` is a full index map entry from GetInterfaceInfo.
        let result = unsafe { IpReleaseAddress(&entry) };
        win32(result)
    }

    fn renew_lease(&self, adapter_id: &str) -> io::Result<()> {
        if self.asks {
            return lease_script(adapter_id, &["RenewDHCPLease"]);
        }
        let entry = interface_entry(adapter_id)?;
        // SAFETY: `entry` is a full index map entry from GetInterfaceInfo.
        let result = unsafe { IpRenewAddress(&entry) };
        win32(result)
    }

    fn new_leases(&self, adapter_ids: &[String]) -> Vec<io::Result<()>> {
        if !self.asks {
            return adapter_ids
                .iter()
                .map(|id| {
                    self.release_lease(id)?;
                    self.renew_lease(id)
                })
                .collect();
        }
        new_leases_asking(adapter_ids)
    }

    fn byte_counters(&self) -> io::Result<Vec<ByteCounters>> {
        let mut adapters = Vec::new();
        for_each_adapter(|raw| {
            // SAFETY: Windows fills AdapterName; the union's struct form is
            // always filled.
            let id = unsafe { raw.AdapterName.to_string() }.unwrap_or_default();
            adapters.push((id, unsafe { raw.Anonymous1.Anonymous.IfIndex }));
        })?;
        let mut counters = Vec::with_capacity(adapters.len());
        for (adapter_id, index) in adapters {
            let mut row = MIB_IF_ROW2 {
                InterfaceIndex: index,
                ..Default::default()
            };
            // SAFETY: `row` names the interface; Windows fills the rest.
            if unsafe { GetIfEntry2(&mut row) } != ERROR_SUCCESS {
                continue; // gone since it was listed
            }
            counters.push(ByteCounters {
                adapter_id,
                received: row.InOctets,
                sent: row.OutOctets,
            });
        }
        Ok(counters)
    }

    fn address_answers(&self, adapter_id: &str, address: Ipv4Addr) -> io::Result<bool> {
        let found = find(adapter_id)?;
        let mut row = MIB_IPNET_ROW2 {
            InterfaceIndex: found.index,
            Address: SOCKADDR_INET {
                Ipv4: SOCKADDR_IN {
                    sin_family: AF_INET,
                    sin_addr: IN_ADDR {
                        S_un: IN_ADDR_0 {
                            S_addr: u32::from_ne_bytes(address.octets()),
                        },
                    },
                    ..Default::default()
                },
            },
            ..Default::default()
        };
        // SAFETY: `row` names the interface and address to resolve.
        let result = unsafe { ResolveIpNetEntry2(&mut row, None) };
        if result == ERROR_BAD_NET_NAME {
            return Ok(false);
        }
        win32(result.0)?;
        Ok(row.State != NlnsUnreachable && row.State != NlnsIncomplete)
    }

    fn computer_name(&self) -> io::Result<String> {
        std::env::var("COMPUTERNAME").map_err(|_| io::Error::other("the computer has no name"))
    }
}

/// What the changes need to know about an adapter.
pub(super) struct Found {
    pub(super) index: u32,
    dhcp: bool,
}

pub(super) fn find(adapter_id: &str) -> io::Result<Found> {
    let mut found = None;
    for_each_adapter(|raw| {
        // SAFETY: Windows fills AdapterName.
        let id = unsafe { raw.AdapterName.to_string() }.unwrap_or_default();
        if found.is_none() && id.eq_ignore_ascii_case(adapter_id) {
            found = Some(Found {
                // SAFETY: the union's struct form is always filled.
                index: unsafe { raw.Anonymous1.Anonymous.IfIndex },
                dhcp: unsafe { raw.Anonymous2.Flags } & IP_ADAPTER_DHCP_ENABLED != 0,
            });
        }
    })?;
    found.ok_or_else(|| not_found(adapter_id))
}

/// The adapter's number in Windows' route table.
pub(super) fn index_of(adapter_id: &str) -> io::Result<u32> {
    find(adapter_id).map(|found| found.index)
}

fn not_found(adapter_id: &str) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, format!("no adapter {adapter_id}"))
}

/// Calls `visit` for each adapter Windows lists, skipping loopback and
/// tunnels.
fn for_each_adapter(mut visit: impl FnMut(&IP_ADAPTER_ADDRESSES_LH)) -> io::Result<()> {
    let buffer = adapter_addresses()?;
    let mut next = buffer.first().map_or(std::ptr::null(), |first| {
        first as *const IP_ADAPTER_ADDRESSES_LH
    });
    while !next.is_null() {
        // SAFETY: the list lives in `buffer`, which outlives this loop.
        let raw = unsafe { &*next };
        next = raw.Next;
        if raw.IfType != IF_TYPE_SOFTWARE_LOOPBACK && raw.IfType != IF_TYPE_TUNNEL {
            visit(raw);
        }
    }
    Ok(())
}

/// The adapter's entry in Windows' interface table, which names adapters
/// `\DEVICE\TCPIP_{GUID}`.
fn interface_entry(adapter_id: &str) -> io::Result<IP_ADAPTER_INDEX_MAP> {
    let mut size: u32 = 0;
    // SAFETY: asks only for the size.
    let first = unsafe { GetInterfaceInfo(None, &mut size) };
    if first != ERROR_INSUFFICIENT_BUFFER.0 {
        win32(first)?;
        return Err(not_found(adapter_id));
    }
    let entries = (size as usize).div_ceil(size_of::<IP_ADAPTER_INDEX_MAP>()) + 1;
    let mut buffer = vec![IP_ADAPTER_INDEX_MAP::default(); entries];
    size = (entries * size_of::<IP_ADAPTER_INDEX_MAP>()) as u32;
    let table = buffer.as_mut_ptr().cast::<IP_INTERFACE_INFO>();
    // SAFETY: `buffer` is `size` bytes and aligned for the table.
    win32(unsafe { GetInterfaceInfo(Some(table), &mut size) })?;
    // SAFETY: Windows filled the table; `Adapter` holds `NumAdapters` entries.
    let adapters = unsafe {
        std::slice::from_raw_parts(
            (&raw const (*table).Adapter).cast::<IP_ADAPTER_INDEX_MAP>(),
            (*table).NumAdapters.max(0) as usize,
        )
    };
    let wanted = adapter_id.to_ascii_uppercase();
    adapters
        .iter()
        .find(|entry| {
            let length = entry.Name.iter().position(|&c| c == 0).unwrap_or(128);
            String::from_utf16_lossy(&entry.Name[..length])
                .to_ascii_uppercase()
                .ends_with(&wanted)
        })
        .copied()
        .ok_or_else(|| not_found(adapter_id))
}

fn win32(result: u32) -> io::Result<()> {
    if result == ERROR_SUCCESS.0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(result as i32))
    }
}

/// Arguments for one `netsh interface ipv4`.
pub(super) type NetshCommand = Vec<String>;

pub(super) fn command(arguments: &[&str]) -> NetshCommand {
    arguments.iter().map(|a| (*a).to_owned()).collect()
}

impl WindowsHost {
    /// Runs `netsh interface ipv4` with each of `commands`, in order; as
    /// administrator after one prompt where Windows asks.
    pub(super) fn netsh(&self, commands: &[NetshCommand]) -> io::Result<()> {
        if !self.asks {
            return commands.iter().try_for_each(|command| netsh(command));
        }
        let mut script = Script::new();
        netsh_steps(&mut script, commands);
        elevated::run(&script)
    }
}

pub(super) fn netsh_steps(script: &mut Script, commands: &[NetshCommand]) {
    for command in commands {
        let mut arguments = vec!["interface".to_owned(), "ipv4".to_owned()];
        arguments.extend(command.iter().cloned());
        script.run("netsh", &arguments);
    }
}

/// Steps that give an adapter its settings back after sharing, for the
/// script that ends sharing. The adapter can be on DHCP again by then, if
/// Windows put that back itself; netsh fails on that, and it is fine.
pub(super) fn give_back_steps(
    script: &mut Script,
    adapter_id: &str,
    settings: &Ipv4Settings,
) -> io::Result<()> {
    let mut found = find(adapter_id)?;
    found.dhcp = false; // Sharing gives the adapter a fixed address.
    let address = address_commands(&found, &[], settings.address);
    match settings.address {
        AddressSettings::Dhcp => {
            script.step(
                "turning DHCP on again",
                format!(
                    "$o=& {} interface ipv4 set address {} source=dhcp;\
                     if($LASTEXITCODE -ne 0 -and [Microsoft.Win32.Registry]::GetValue({},\
                     'EnableDHCP',0) -ne 1){{throw 'failed'}}",
                    system_program("netsh"),
                    quote(&format!("name={}", found.index)),
                    quote(&format!(
                        r"HKEY_LOCAL_MACHINE\{}",
                        interface_key(adapter_id)
                    )),
                ),
            );
        }
        AddressSettings::Static { .. } => {
            netsh_steps(script, &address);
            script.step("turning DHCP off", dhcp_off_step(adapter_id));
        }
    }
    netsh_steps(script, &dns_commands(&found, &settings.dns));
    Ok(())
}

fn delete_address(index: u32, address: Ipv4Addr) -> NetshCommand {
    command(&[
        "delete",
        "address",
        &format!("name={index}"),
        &format!("address={address}"),
    ])
}

/// The commands that give an adapter this address. `manual` holds the
/// addresses typed in for an adapter that is on DHCP already.
fn address_commands(
    found: &Found,
    manual: &[Ipv4Addr],
    address: AddressSettings,
) -> Vec<NetshCommand> {
    let name = format!("name={}", found.index);
    match address {
        // netsh fails if DHCP is already on, and then leaves any static
        // address in place: remove those so only DHCP's remain.
        AddressSettings::Dhcp if found.dhcp => manual
            .iter()
            .map(|address| delete_address(found.index, *address))
            .collect(),
        AddressSettings::Dhcp => vec![command(&["set", "address", &name, "source=dhcp"])],
        AddressSettings::Static { address, gateway } => {
            let mask = matools_netlogic::subnet::mask_from_prefix(address.prefix);
            let gateway = gateway.map_or("none".to_string(), |g| g.to_string());
            vec![command(&[
                "set",
                "address",
                &name,
                "source=static",
                &format!("address={}", address.address),
                &format!("mask={mask}"),
                &format!("gateway={gateway}"),
            ])]
        }
    }
}

fn dns_commands(found: &Found, dns: &DnsSettings) -> Vec<NetshCommand> {
    let name = format!("name={}", found.index);
    let servers = match dns {
        DnsSettings::Automatic => {
            return vec![command(&["set", "dnsservers", &name, "source=dhcp"])];
        }
        DnsSettings::Manual(servers) => servers,
    };
    let Some((first, rest)) = servers.split_first() else {
        return vec![command(&[
            "set",
            "dnsservers",
            &name,
            "source=static",
            "address=none",
        ])];
    };
    let mut commands = vec![command(&[
        "set",
        "dnsservers",
        &name,
        "source=static",
        &format!("address={first}"),
        "register=primary",
        "validate=no",
    ])];
    commands.extend(rest.iter().enumerate().map(|(position, server)| {
        command(&[
            "add",
            "dnsservers",
            &name,
            &format!("address={server}"),
            &format!("index={}", position + 2),
            "validate=no",
        ])
    }));
    commands
}

fn kept_dhcp() -> io::Error {
    io::Error::other("Windows kept DHCP on for this adapter after the static address was saved")
}

/// PowerShell for what [`dhcp_off`] does, where it is still needed.
fn dhcp_off_step(adapter_id: &str) -> String {
    format!(
        "$k=[Microsoft.Win32.Registry]::LocalMachine.OpenSubKey({},$true);\
         if($k.GetValue('EnableDHCP',0) -ne 0)\
         {{$k.SetValue('EnableDHCP',0,[Microsoft.Win32.RegistryValueKind]::DWord)}};$k.Close()",
        quote(&interface_key(adapter_id).to_string())
    )
}

/// PowerShell that has Windows release or renew an adapter's lease
/// (`methods` of its Win32_NetworkAdapterConfiguration).
fn lease_step(adapter_id: &str, methods: &[&str]) -> String {
    let query = format!(
        "select * from Win32_NetworkAdapterConfiguration where SettingID='{}'",
        adapter_id.replace(['\'', '\\'], "")
    );
    let calls: String = methods
        .iter()
        .map(|method| {
            // 1: done, but only complete after a restart.
            format!("$v=$c.InvokeMethod('{method}',[object[]]@());if($v -gt 1){{throw 'failed'}};")
        })
        .collect();
    format!(
        "$s=[System.Management.ManagementObjectSearcher]::new({});$n=0;\
         foreach($c in $s.Get()){{$n++;{calls}}};if($n -ne 1){{throw 'no adapter'}}",
        quote(&query)
    )
}

fn lease_script(adapter_id: &str, methods: &[&str]) -> io::Result<()> {
    find(adapter_id)?;
    let mut script = Script::new();
    script.step("the DHCP lease", lease_step(adapter_id, methods));
    elevated::run(&script)
}

/// New leases for several adapters with one prompt: `$bad` collects a bit
/// for each adapter that failed, passed back in the exit code.
fn new_leases_asking(adapter_ids: &[String]) -> Vec<io::Result<()>> {
    const FAILED: u32 = 0x1000_0000;
    let mut code = String::from("$bad=0");
    for (index, id) in adapter_ids.iter().enumerate().take(28) {
        code.push_str(&format!(
            ";try{{{}}}catch{{$bad=$bad -bor {}}}",
            lease_step(id, &["ReleaseDHCPLease", "RenewDHCPLease"]),
            1u32 << index
        ));
    }
    code.push_str(&format!(";if($bad -ne 0){{exit ({FAILED}+$bad)}}"));
    let mut script = Script::new();
    script.step("the DHCP leases", code);
    let result = elevated::run_for_code(&script);
    (0..adapter_ids.len())
        .map(|index| match &result {
            Ok(code) if *code & FAILED != 0 && index < 28 => {
                if code & (1 << index) == 0 {
                    Ok(())
                } else {
                    Err(io::Error::other("no new lease"))
                }
            }
            Ok(code) => script.outcome(*code),
            Err(error) => Err(io::Error::new(error.kind(), error.to_string())),
        })
        .collect()
}

/// Runs `netsh interface ipv4 <arguments>` without a console window.
fn netsh(arguments: &[String]) -> io::Result<()> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = Command::new(super::system_tool("netsh"))
        .args(["interface", "ipv4"])
        .args(arguments)
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stdout);
    Err(io::Error::other(format!(
        "netsh interface ipv4 {}: {}",
        arguments.join(" "),
        said.trim()
    )))
}

/// Turns DHCP off in the adapter's TCP/IP settings, where Windows keeps it
/// for the adapter now and after a restart.
fn dhcp_off(adapter_id: &str) -> io::Result<()> {
    let off: u32 = 0;
    // SAFETY: `off` is a DWORD of the size given.
    let result = unsafe {
        RegSetKeyValueW(
            HKEY_LOCAL_MACHINE,
            &interface_key(adapter_id),
            &HSTRING::from("EnableDHCP"),
            REG_DWORD.0,
            Some((&raw const off).cast()),
            size_of::<u32>() as u32,
        )
    };
    win32(result.0)
}

/// Whether DHCP is off now, given TCP/IP a moment to notice the change.
fn dhcp_went_off(adapter_id: &str) -> io::Result<bool> {
    for _ in 0..20 {
        if !find(adapter_id)?.dhcp {
            return Ok(true);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Ok(false)
}

/// The adapter's TCP/IP settings key, under HKEY_LOCAL_MACHINE.
fn interface_key(adapter_id: &str) -> HSTRING {
    HSTRING::from(format!(
        r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\{adapter_id}"
    ))
}

/// The addresses typed in for the adapter (not from DHCP or automatic).
fn manual_addresses(adapter_id: &str) -> io::Result<Vec<Ipv4Addr>> {
    let mut manual = Vec::new();
    for_each_adapter(|raw| {
        // SAFETY: Windows fills AdapterName and the address list.
        let id = unsafe { raw.AdapterName.to_string() }.unwrap_or_default();
        if !id.eq_ignore_ascii_case(adapter_id) {
            return;
        }
        let mut unicast = raw.FirstUnicastAddress;
        while !unicast.is_null() {
            let entry = unsafe { &*unicast };
            if entry.PrefixOrigin == IpPrefixOriginManual {
                manual.extend(ipv4(&entry.Address));
            }
            unicast = entry.Next;
        }
    })?;
    Ok(manual)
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
    let key = interface_key(adapter_id);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The scripts that can't be tried without changing the PC's network:
    /// PowerShell at least takes them, and they find the adapter.
    #[test]
    fn the_scripts_for_leases_and_addresses_are_sound() {
        let adapter = WindowsHost::new().adapters().unwrap().remove(0);
        let mut found = Script::new();
        found.step("finding the adapter", lease_step(&adapter.id, &[]));
        elevated::run_directly(&found).unwrap();

        let mut missing = Script::new();
        missing.step("finding no adapter", lease_step("{NONE}", &[]));
        assert!(elevated::run_directly(&missing).is_err());

        let mut parsed = Script::new();
        for code in [
            lease_step(&adapter.id, &["ReleaseDHCPLease", "RenewDHCPLease"]),
            dhcp_off_step(&adapter.id),
        ] {
            parsed.step(
                "reading a script",
                format!("$null=[scriptblock]::Create({})", quote(&code)),
            );
        }
        elevated::run_directly(&parsed).unwrap();
    }
}
