//! Windows Firewall through its COM interface (`INetFwPolicy2`).

use std::ffi::c_void;
use std::io;
use std::mem::ManuallyDrop;

use windows::Win32::Foundation::{E_OUTOFMEMORY, VARIANT_BOOL, VARIANT_TRUE};
use windows::Win32::NetworkManagement::WindowsFirewall::{
    INetFwPolicy2, INetFwRule, INetFwRules, NET_FW_ACTION_ALLOW, NET_FW_PROFILE2_DOMAIN,
    NET_FW_PROFILE2_PRIVATE, NET_FW_PROFILE2_PUBLIC, NET_FW_RULE_DIR_IN, NetFwPolicy2, NetFwRule,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Ole::{
    IEnumVARIANT, SafeArrayCreateVector, SafeArrayDestroy, SafeArrayPutElement,
};
use windows::Win32::System::Variant::{
    VARENUM, VARIANT, VT_ARRAY, VT_BSTR, VT_DISPATCH, VT_VARIANT, VariantClear,
};
use windows::core::{BSTR, Interface};

use super::WindowsHost;
use crate::Firewall;
use crate::firewall::{InboundRule, NetworkProfiles, RuleProtocol};

impl Firewall for WindowsHost {
    fn firewall_rule_names(&self) -> io::Result<Vec<String>> {
        let _com = Com::init();
        rule_names(&rules()?).map_err(io::Error::other)
    }

    fn add_firewall_rule(&self, wanted: &InboundRule) -> io::Result<()> {
        let _com = Com::init();
        let rules = rules()?;
        // Protocol numbers: ICMP 1, TCP 6, UDP 17, ICMPv6 58.
        let (protocol, icmp, port) = match wanted.protocol {
            RuleProtocol::IcmpV4Echo => (1, Some("8:*"), None),
            RuleProtocol::IcmpV6Echo => (58, Some("128:*"), None),
            RuleProtocol::Udp(port) => (17, None, Some(port.to_string())),
            RuleProtocol::Tcp(port) => (6, None, Some(port.to_string())),
            RuleProtocol::TcpRange(first, last) => (6, None, Some(format!("{first}-{last}"))),
        };
        unsafe {
            let rule: INetFwRule = CoCreateInstance(&NetFwRule, None, CLSCTX_INPROC_SERVER)?;
            rule.SetName(&BSTR::from(wanted.name.as_str()))?;
            rule.SetDescription(&BSTR::from(wanted.description.as_str()))?;
            rule.SetGrouping(&BSTR::from("MaTools"))?;
            rule.SetProtocol(protocol)?;
            if let Some(icmp) = icmp {
                rule.SetIcmpTypesAndCodes(&BSTR::from(icmp))?;
            }
            if let Some(port) = port {
                rule.SetLocalPorts(&BSTR::from(port.as_str()))?;
            }
            if let Some(interface) = &wanted.interface {
                // By adapter, not by its address: devices on the link also
                // send to 255.255.255.255 (DHCP Discover, MNDP), which a
                // rule for the adapter's address would not let in.
                let mut interfaces = name_list(interface)?;
                let set = rule.SetInterfaces(&interfaces);
                VariantClear(&mut interfaces)?;
                set?;
            }
            rule.SetDirection(NET_FW_RULE_DIR_IN)?;
            rule.SetAction(NET_FW_ACTION_ALLOW)?;
            rule.SetProfiles(profile_mask(wanted.profiles))?;
            rule.SetEnabled(VARIANT_TRUE)?;
            rules.Add(&rule)?;
        }
        Ok(())
    }

    fn firewall_rule_profiles(&self, name: &str) -> io::Result<Option<NetworkProfiles>> {
        let _com = Com::init();
        let mut found = None;
        for_each_rule(&rules()?, |rule| {
            if unsafe { rule.Name() }? == name {
                let profiles = profiles_from_mask(unsafe { rule.Profiles() }?);
                found = Some(found.map_or(profiles, |f: NetworkProfiles| f.union(profiles)));
            }
            Ok(())
        })
        .map_err(io::Error::other)?;
        Ok(found)
    }

    fn remove_firewall_rules_named(&self, name: &str) -> io::Result<()> {
        let _com = Com::init();
        let rules = rules()?;
        // `Remove` takes away one rule per call; a name can be shared.
        let count = rule_names(&rules)
            .map_err(io::Error::other)?
            .iter()
            .filter(|rule| *rule == name)
            .count();
        let name = BSTR::from(name);
        for _ in 0..count {
            unsafe { rules.Remove(&name) }.map_err(io::Error::other)?;
        }
        Ok(())
    }

    fn rule_group_enabled(&self, group: &str, profiles: NetworkProfiles) -> io::Result<bool> {
        let _com = Com::init();
        let enabled =
            unsafe { policy()?.IsRuleGroupEnabled(profile_mask(profiles), &BSTR::from(group)) }?;
        Ok(enabled.as_bool())
    }

    fn enable_rule_group(
        &self,
        group: &str,
        profiles: NetworkProfiles,
        enabled: bool,
    ) -> io::Result<()> {
        let _com = Com::init();
        unsafe {
            policy()?.EnableRuleGroup(
                profile_mask(profiles),
                &BSTR::from(group),
                VARIANT_BOOL::from(enabled),
            )
        }?;
        Ok(())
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

fn policy() -> io::Result<INetFwPolicy2> {
    Ok(unsafe { CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER) }?)
}

fn rules() -> io::Result<INetFwRules> {
    Ok(unsafe { policy()?.Rules() }?)
}

fn rule_names(rules: &INetFwRules) -> windows::core::Result<Vec<String>> {
    let mut names = Vec::new();
    for_each_rule(rules, |rule| {
        names.push(unsafe { rule.Name() }?.to_string());
        Ok(())
    })?;
    Ok(names)
}

/// Calls `visit` with every rule, in the order Windows lists them.
fn for_each_rule(
    rules: &INetFwRules,
    mut visit: impl FnMut(&INetFwRule) -> windows::core::Result<()>,
) -> windows::core::Result<()> {
    let rules: IEnumVARIANT = unsafe { rules._NewEnum() }?.cast()?;
    loop {
        let mut item = [VARIANT::default()];
        let mut fetched = 0u32;
        unsafe { rules.Next(&mut item, &mut fetched) }.ok()?;
        if fetched == 0 {
            return Ok(());
        }
        let rule = as_rule(&item[0]);
        let visited = match rule {
            Ok(Some(rule)) => visit(&rule),
            Ok(None) => Ok(()),
            Err(error) => Err(error),
        };
        unsafe { VariantClear(&mut item[0]) }?;
        visited?;
    }
}

fn as_rule(item: &VARIANT) -> windows::core::Result<Option<INetFwRule>> {
    unsafe {
        let inner = &item.Anonymous.Anonymous;
        if inner.vt != VT_DISPATCH {
            return Ok(None);
        }
        let Some(dispatch) = inner.Anonymous.pdispVal.as_ref() else {
            return Ok(None);
        };
        Ok(Some(dispatch.cast()?))
    }
}

/// A VARIANT holding a one-item array of `name`, as `INetFwRule::Interfaces`
/// takes it. Release it with `VariantClear`.
fn name_list(name: &str) -> windows::core::Result<VARIANT> {
    unsafe {
        let array = SafeArrayCreateVector(VT_VARIANT, 0, 1);
        if array.is_null() {
            return Err(E_OUTOFMEMORY.into());
        }
        let mut item = VARIANT::default();
        (*item.Anonymous.Anonymous).vt = VT_BSTR;
        (*item.Anonymous.Anonymous).Anonymous.bstrVal = ManuallyDrop::new(BSTR::from(name));
        // The array keeps its own copy of the item.
        let put = SafeArrayPutElement(array, &0, &item as *const VARIANT as *const c_void);
        VariantClear(&mut item)?;
        if let Err(error) = put {
            let _ = SafeArrayDestroy(array);
            return Err(error);
        }
        let mut list = VARIANT::default();
        (*list.Anonymous.Anonymous).vt = VARENUM(VT_ARRAY.0 | VT_VARIANT.0);
        (*list.Anonymous.Anonymous).Anonymous.parray = array;
        Ok(list)
    }
}

fn profile_mask(profiles: NetworkProfiles) -> i32 {
    let mut mask = 0;
    if profiles.domain {
        mask |= NET_FW_PROFILE2_DOMAIN.0;
    }
    if profiles.private {
        mask |= NET_FW_PROFILE2_PRIVATE.0;
    }
    if profiles.public {
        mask |= NET_FW_PROFILE2_PUBLIC.0;
    }
    mask
}

fn profiles_from_mask(mask: i32) -> NetworkProfiles {
    NetworkProfiles {
        domain: mask & NET_FW_PROFILE2_DOMAIN.0 != 0,
        private: mask & NET_FW_PROFILE2_PRIVATE.0 != 0,
        public: mask & NET_FW_PROFILE2_PUBLIC.0 != 0,
    }
}
