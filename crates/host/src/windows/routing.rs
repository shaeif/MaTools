//! Routes and forwarding: read through IP Helper; changed through `netsh`.

use std::collections::HashSet;
use std::io;
use std::net::Ipv4Addr;
use std::os::windows::process::CommandExt;
use std::process::Command;

use windows::Win32::NetworkManagement::IpHelper::{
    ConvertInterfaceLuidToAlias, FreeMibTable, GetIpForwardTable2, GetIpInterfaceTable,
    MIB_IPFORWARD_TABLE2, MIB_IPINTERFACE_TABLE,
};
use windows::Win32::Networking::WinSock::{
    AF_INET, MIB_IPPROTO_NETMGMT, NlroManual, SOCKADDR_INET,
};

use super::adapters::{NetshCommand, command, index_of, netsh_steps};
use super::{WindowsHost, elevated};
use crate::Adapters;
use crate::Routing;
use crate::elevation::{Script, WINDOWS_MODULES};
use crate::routing::{Route, RouteChange, RouteKey, RoutingInterface};

impl Routing for WindowsHost {
    fn routes(&self) -> io::Result<Vec<Route>> {
        let persistent = persistent_routes()?;
        let mut table: *mut MIB_IPFORWARD_TABLE2 = std::ptr::null_mut();
        // SAFETY: Windows allocates the table; it is freed below.
        unsafe { GetIpForwardTable2(AF_INET, &mut table) }
            .ok()
            .map_err(io::Error::other)?;
        // SAFETY: the table holds `NumEntries` rows after its header.
        let rows = unsafe {
            std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize)
        };
        let routes = rows
            .iter()
            .map(|row| {
                let gateway = ipv4(&row.NextHop);
                let key = RouteKey {
                    destination: ipv4(&row.DestinationPrefix.Prefix),
                    prefix: row.DestinationPrefix.PrefixLength,
                    gateway: (!gateway.is_unspecified()).then_some(gateway),
                    interface: row.InterfaceIndex,
                };
                Route {
                    metric: row.Metric,
                    manual: row.Origin == NlroManual && row.Protocol == MIB_IPPROTO_NETMGMT,
                    persistent: persistent.contains(&key),
                    key,
                }
            })
            .collect();
        // SAFETY: allocated by GetIpForwardTable2 above.
        unsafe { FreeMibTable(table as *const _) };
        Ok(routes)
    }

    fn routing_interfaces(&self) -> io::Result<Vec<RoutingInterface>> {
        let adapters: Vec<(u32, String)> = self
            .adapters()?
            .into_iter()
            .filter_map(|a| Some((index_of(&a.id).ok()?, a.id)))
            .collect();
        let mut table: *mut MIB_IPINTERFACE_TABLE = std::ptr::null_mut();
        // SAFETY: Windows allocates the table; it is freed below.
        unsafe { GetIpInterfaceTable(AF_INET, &mut table) }
            .ok()
            .map_err(io::Error::other)?;
        // SAFETY: the table holds `NumEntries` rows after its header.
        let rows = unsafe {
            std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize)
        };
        let interfaces = rows
            .iter()
            .map(|row| {
                let mut name = [0u16; 257];
                // SAFETY: the buffer has room for the longest name.
                let named = unsafe { ConvertInterfaceLuidToAlias(&row.InterfaceLuid, &mut name) };
                let length = name.iter().position(|&c| c == 0).unwrap_or(0);
                RoutingInterface {
                    interface: row.InterfaceIndex,
                    adapter_id: adapters
                        .iter()
                        .find(|(index, _)| *index == row.InterfaceIndex)
                        .map(|(_, id)| id.clone()),
                    name: if named.is_ok() && length > 0 {
                        String::from_utf16_lossy(&name[..length])
                    } else {
                        row.InterfaceIndex.to_string()
                    },
                    connected: row.Connected,
                    forwarding: row.ForwardingEnabled,
                    metric: row.Metric,
                    automatic_metric: row.UseAutomaticMetric,
                }
            })
            .collect();
        // SAFETY: allocated by GetIpInterfaceTable above.
        unsafe { FreeMibTable(table as *const _) };
        Ok(interfaces)
    }

    fn change_routes(&self, changes: &[RouteChange]) -> io::Result<()> {
        let commands: Vec<_> = changes.iter().map(route_command).collect();
        self.netsh(&commands)
    }

    fn set_routing_interface(
        &self,
        interface: u32,
        forwarding: bool,
        metric: Option<u32>,
    ) -> io::Result<()> {
        let mut wanted = command(&[
            "set",
            "interface",
            &format!("interface={interface}"),
            &format!(
                "forwarding={}",
                if forwarding { "enabled" } else { "disabled" }
            ),
        ]);
        if let Some(metric) = metric {
            wanted.push(format!("metric={metric}"));
        }
        let automatic = self
            .routing_interfaces()?
            .iter()
            .any(|i| i.interface == interface && i.automatic_metric);
        if metric.is_some() || automatic {
            return self.netsh(&[wanted]);
        }
        // netsh can't hand the metric back to Windows (its metric=0 is
        // really 0); Windows' own cmdlet can.
        let mut script = Script::new();
        netsh_steps(&mut script, &[wanted]);
        script.step(
            "making the metric automatic",
            format!(
                "{WINDOWS_MODULES};Set-NetIPInterface -InterfaceIndex {interface} \
                 -AddressFamily IPv4 -AutomaticMetric Enabled"
            ),
        );
        if self.asks {
            elevated::run(&script)
        } else {
            elevated::run_directly(&script)
        }
    }
}

fn route_command(change: &RouteChange) -> NetshCommand {
    let (verb, key, metric, persistent) = match change {
        RouteChange::Add {
            key,
            metric,
            persistent,
        } => ("add", key, Some(metric), *persistent),
        RouteChange::SetMetric {
            key,
            metric,
            persistent,
        } => ("set", key, Some(metric), *persistent),
        RouteChange::Remove { key, persistent } => ("delete", key, None, *persistent),
    };
    let mut arguments = command(&[
        verb,
        "route",
        &format!("prefix={}/{}", key.destination, key.prefix),
        &format!("interface={}", key.interface),
    ]);
    if let Some(gateway) = key.gateway {
        arguments.push(format!("nexthop={gateway}"));
    }
    if let Some(metric) = metric {
        arguments.push(format!("metric={metric}"));
    }
    // `active` lasts until a restart; `persistent` is both.
    arguments.push(format!(
        "store={}",
        if persistent { "persistent" } else { "active" }
    ));
    arguments
}

fn ipv4(address: &SOCKADDR_INET) -> Ipv4Addr {
    // SAFETY: the tables were asked for AF_INET, the IPv4 form of the union.
    Ipv4Addr::from(unsafe { address.Ipv4.sin_addr.S_un.S_addr }.to_ne_bytes())
}

/// The routes that come back after a restart: IP Helper doesn't say, netsh
/// lists them.
fn persistent_routes() -> io::Result<HashSet<RouteKey>> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = Command::new(super::system_tool("netsh"))
        .args(["interface", "ipv4", "show", "route", "store=persistent"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(persistent_route)
        .collect())
}

/// One line of netsh's list, `No  Manual  1  10.0.0.0/8  7  192.168.1.1`.
/// Only the prefix, the index after it and the gateway are read, so the
/// words, which are in Windows' language, don't matter.
fn persistent_route(line: &str) -> Option<RouteKey> {
    let mut words = line.split_whitespace();
    let (destination, prefix) = words.by_ref().find_map(|word| {
        let (address, prefix) = word.split_once('/')?;
        Some((address.parse().ok()?, prefix.parse().ok()?))
    })?;
    Some(RouteKey {
        destination,
        prefix,
        interface: words.next()?.parse().ok()?,
        gateway: words.next().and_then(|word| word.parse().ok()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(gateway: Option<[u8; 4]>) -> RouteKey {
        RouteKey {
            destination: Ipv4Addr::new(10, 20, 0, 0),
            prefix: 16,
            gateway: gateway.map(Ipv4Addr::from),
            interface: 7,
        }
    }

    #[test]
    fn persistent_routes_are_read_whatever_the_language() {
        assert_eq!(
            persistent_route("Nein     Manuell   1    10.20.0.0/16    7  192.168.1.1"),
            Some(key(Some([192, 168, 1, 1])))
        );
        assert_eq!(
            persistent_route("No  Manual  1  10.20.0.0/16  7  Ethernet"),
            Some(key(None))
        );
        assert_eq!(persistent_route("Publish  Type  Met  Prefix  Idx"), None);
    }

    #[test]
    fn a_route_names_its_adapter_by_number_and_says_how_long_it_lasts() {
        let add = RouteChange::Add {
            key: key(Some([192, 168, 1, 1])),
            metric: 5,
            persistent: false,
        };
        assert_eq!(
            route_command(&add).join(" "),
            "add route prefix=10.20.0.0/16 interface=7 nexthop=192.168.1.1 metric=5 store=active"
        );
        let remove = RouteChange::Remove {
            key: key(None),
            persistent: true,
        };
        assert_eq!(
            route_command(&remove).join(" "),
            "delete route prefix=10.20.0.0/16 interface=7 store=persistent"
        );
    }

    #[test]
    fn this_pcs_routes_and_interfaces_can_be_read() {
        let host = WindowsHost::new();
        let interfaces = host.routing_interfaces().unwrap();
        let routes = host.routes().unwrap();

        assert!(!routes.is_empty());
        for route in &routes {
            assert!(
                interfaces
                    .iter()
                    .any(|i| i.interface == route.key.interface),
                "{route:?}"
            );
        }
    }
}
