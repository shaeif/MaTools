//! Windows Firewall through its COM interface (`INetFwPolicy2`).

use std::io;

use windows::Win32::NetworkManagement::WindowsFirewall::{
    INetFwPolicy2, INetFwRule, INetFwRules, NetFwPolicy2,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Ole::IEnumVARIANT;
use windows::Win32::System::Variant::{VARIANT, VT_DISPATCH, VariantClear};
use windows::core::{BSTR, Interface};

use super::WindowsHost;
use crate::Firewall;

impl Firewall for WindowsHost {
    fn firewall_rule_names(&self) -> io::Result<Vec<String>> {
        let _com = Com::init();
        rule_names(&rules()?).map_err(io::Error::other)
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

fn rules() -> io::Result<INetFwRules> {
    unsafe {
        let policy: INetFwPolicy2 = CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER)?;
        Ok(policy.Rules()?)
    }
}

fn rule_names(rules: &INetFwRules) -> windows::core::Result<Vec<String>> {
    let rules: IEnumVARIANT = unsafe { rules._NewEnum() }?.cast()?;
    let mut names = Vec::new();
    loop {
        let mut item = [VARIANT::default()];
        let mut fetched = 0u32;
        unsafe { rules.Next(&mut item, &mut fetched) }.ok()?;
        if fetched == 0 {
            return Ok(names);
        }
        let name = rule_name(&item[0]);
        unsafe { VariantClear(&mut item[0]) }?;
        if let Some(name) = name? {
            names.push(name);
        }
    }
}

fn rule_name(item: &VARIANT) -> windows::core::Result<Option<String>> {
    unsafe {
        let inner = &item.Anonymous.Anonymous;
        if inner.vt != VT_DISPATCH {
            return Ok(None);
        }
        let Some(dispatch) = inner.Anonymous.pdispVal.as_ref() else {
            return Ok(None);
        };
        let rule: INetFwRule = dispatch.cast()?;
        Ok(Some(rule.Name()?.to_string()))
    }
}
