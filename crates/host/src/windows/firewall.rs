//! Windows Firewall through its COM interface (`INetFwPolicy2`).

use std::ffi::c_void;
use std::io;
use std::mem::ManuallyDrop;

use windows::Win32::Foundation::{E_OUTOFMEMORY, VARIANT_BOOL, VARIANT_TRUE};
use windows::Win32::NetworkManagement::WindowsFirewall::{
    INetFwPolicy2, INetFwRule, INetFwRules, NET_FW_ACTION_ALLOW, NET_FW_ACTION_BLOCK,
    NET_FW_PROFILE2_DOMAIN, NET_FW_PROFILE2_PRIVATE, NET_FW_PROFILE2_PUBLIC, NET_FW_RULE_DIR_IN,
    NET_FW_RULE_DIR_OUT, NetFwPolicy2, NetFwRule,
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

use super::{WindowsHost, elevated};
use crate::Firewall;
use crate::elevation::{Script, quote};
use crate::firewall::{
    Direction, FirewallRule, FirewallRuleChange, InboundRule, NetworkProfiles, RuleProgram,
    RuleProtocol,
};

impl Firewall for WindowsHost {
    fn firewall_rule_names(&self) -> io::Result<Vec<String>> {
        let _com = Com::init();
        rule_names(&rules()?).map_err(io::Error::other)
    }

    fn windows_firewall_rules(&self) -> io::Result<Vec<FirewallRule>> {
        let _com = Com::init();
        let mut all = Vec::new();
        for_each_rule(&rules()?, |rule| {
            all.push(read_rule(rule)?);
            Ok(())
        })
        .map_err(io::Error::other)?;
        Ok(all)
    }

    fn change_firewall_rule(&self, change: &FirewallRuleChange) -> io::Result<()> {
        if self.asks {
            return change_asking(change);
        }
        let _com = Com::init();
        let rules = rules()?;
        let wanted = match change {
            FirewallRuleChange::Add(rule) => {
                unsafe {
                    let new: INetFwRule = CoCreateInstance(&NetFwRule, None, CLSCTX_INPROC_SERVER)?;
                    write_rule(&new, None, rule)?;
                    rules.Add(&new)?;
                }
                return Ok(());
            }
            FirewallRuleChange::Update { from, .. } => from,
            FirewallRuleChange::Enable(rule, _) | FirewallRuleChange::Remove(rule) => rule,
        };
        let found = find_rule(&rules, wanted)?.ok_or_else(no_such_rule)?;
        unsafe {
            match change {
                FirewallRuleChange::Update { from, to } => write_rule(&found, Some(from), to)?,
                FirewallRuleChange::Enable(_, on) => found.SetEnabled(VARIANT_BOOL::from(*on))?,
                _ => {
                    // `Remove` goes by name, which other rules may share.
                    let name = BSTR::from(removal_name());
                    found.SetName(&name)?;
                    rules.Remove(&name)?;
                }
            }
        }
        Ok(())
    }

    fn replace_firewall_rules(&self, remove: &[String], add: &[InboundRule]) -> io::Result<()> {
        if self.asks {
            return replace_asking(remove, add);
        }
        remove
            .iter()
            .try_for_each(|name| self.remove_firewall_rules_named(name))?;
        add.iter().try_for_each(|rule| self.add_firewall_rule(rule))
    }

    fn has_firewall_rules(&self, wanted: &[InboundRule]) -> io::Result<bool> {
        let _com = Com::init();
        let mut there = Vec::new();
        let mut blocked = false;
        let programs: Vec<String> = wanted
            .iter()
            .filter_map(|w| program_path(w.program))
            .collect();
        for_each_rule(&rules()?, |rule| {
            let read = read_rule(rule)?;
            if blocks_one_of(&read, &programs) {
                blocked = true;
            }
            if wanted.iter().any(|w| w.name == read.name) {
                there.push(read);
            }
            Ok(())
        })
        .map_err(io::Error::other)?;
        Ok(!blocked
            && there.len() == wanted.len()
            && wanted
                .iter()
                .all(|w| there.iter().any(|rule| *rule == as_written(w))))
    }

    fn add_firewall_rule(&self, wanted: &InboundRule) -> io::Result<()> {
        if self.asks {
            return replace_asking(&[], std::slice::from_ref(wanted));
        }
        let _com = Com::init();
        let rules = rules()?;
        let (protocol, icmp, port) = protocol_parts(wanted.protocol);
        unsafe {
            let rule: INetFwRule = CoCreateInstance(&NetFwRule, None, CLSCTX_INPROC_SERVER)?;
            rule.SetName(&BSTR::from(wanted.name.as_str()))?;
            rule.SetDescription(&BSTR::from(described(wanted)))?;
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
            if let Some(program) = program_path(wanted.program) {
                rule.SetApplicationName(&BSTR::from(program))?;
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
        if self.asks {
            return replace_asking(&[name.to_owned()], &[]);
        }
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
        if self.asks {
            let mut script = Script::new();
            script.step(
                "switching a group of Windows Firewall rules",
                format!(
                    "{POLICY};$p.EnableRuleGroup({},{},{})",
                    profile_mask(profiles),
                    quote(group),
                    ps_bool(enabled)
                ),
            );
            return elevated::run(&script);
        }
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

/// Protocol number (ICMP 1, TCP 6, UDP 17, ICMPv6 58), ICMP types, ports.
fn protocol_parts(protocol: RuleProtocol) -> (i32, Option<&'static str>, Option<String>) {
    match protocol {
        RuleProtocol::IcmpV4Echo => (1, Some("8:*"), None),
        RuleProtocol::IcmpV6Echo => (58, Some("128:*"), None),
        RuleProtocol::Udp(port) => (17, None, Some(port.to_string())),
        RuleProtocol::Tcp(port) => (6, None, Some(port.to_string())),
        RuleProtocol::TcpRange(first, last) => (6, None, Some(format!("{first}-{last}"))),
    }
}

/// The description a rule gets. A rule for one program also says which
/// adapter it is for, so [`Firewall::has_firewall_rules`] can tell.
fn described(rule: &InboundRule) -> String {
    match (&rule.program, &rule.interface) {
        (Some(_), Some(interface)) => format!("{} Adapter: {interface}.", rule.description),
        _ => rule.description.clone(),
    }
}

fn program_path(program: Option<RuleProgram>) -> Option<String> {
    let this = std::env::current_exe().ok()?;
    let path = match program? {
        RuleProgram::MaTools => this,
        RuleProgram::Iperf3 => this.with_file_name(r"iperf3\iperf3.exe"),
    };
    Some(path.to_string_lossy().into_owned())
}

/// How [`read_rule`] reads a rule MaTools wrote.
fn as_written(rule: &InboundRule) -> FirewallRule {
    let (protocol, _, ports) = protocol_parts(rule.protocol);
    FirewallRule {
        name: rule.name.clone(),
        description: described(rule),
        group: "MaTools".into(),
        direction: Direction::Inbound,
        allow: true,
        enabled: true,
        protocol,
        remote_ports: if ports.is_some() {
            "*".into()
        } else {
            String::new()
        },
        local_ports: ports.unwrap_or_default(),
        local_addresses: "*".into(),
        remote_addresses: "*".into(),
        program: program_path(rule.program).unwrap_or_default(),
        service: String::new(),
        profiles: rule.profiles,
    }
}

/// Windows adds such a rule when the user cancels its own "allow access"
/// question; it would win over the rule that lets devices in.
fn blocks_one_of(rule: &FirewallRule, programs: &[String]) -> bool {
    !rule.allow
        && rule.enabled
        && rule.direction == Direction::Inbound
        && programs
            .iter()
            .any(|program| program.eq_ignore_ascii_case(&rule.program))
}

fn read_rule(rule: &INetFwRule) -> windows::core::Result<FirewallRule> {
    // Windows fails some reads that don't apply (ports of an ICMP rule).
    let text = |value: windows::core::Result<BSTR>| value.unwrap_or_default().to_string();
    unsafe {
        Ok(FirewallRule {
            name: text(rule.Name()),
            description: text(rule.Description()),
            group: text(rule.Grouping()),
            direction: if rule.Direction()? == NET_FW_RULE_DIR_OUT {
                Direction::Outbound
            } else {
                Direction::Inbound
            },
            allow: rule.Action()? != NET_FW_ACTION_BLOCK,
            enabled: rule.Enabled()?.as_bool(),
            protocol: rule.Protocol()?,
            local_ports: text(rule.LocalPorts()),
            remote_ports: text(rule.RemotePorts()),
            local_addresses: text(rule.LocalAddresses()),
            remote_addresses: text(rule.RemoteAddresses()),
            program: text(rule.ApplicationName()),
            service: text(rule.ServiceName()),
            profiles: profiles_from_mask(rule.Profiles()?),
        })
    }
}

fn find_rule(rules: &INetFwRules, wanted: &FirewallRule) -> io::Result<Option<INetFwRule>> {
    let mut found = None;
    for_each_rule(rules, |rule| {
        if found.is_none() {
            let read = FirewallRule {
                enabled: wanted.enabled,
                ..read_rule(rule)?
            };
            if read == *wanted {
                found = Some(rule.clone());
            }
        }
        Ok(())
    })
    .map_err(io::Error::other)?;
    Ok(found)
}

fn no_such_rule() -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, "the firewall rule is not there")
}

/// A name no other rule has, given to a rule just before it is removed.
fn removal_name() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("MaTools \u{2013} removing {now}")
}

/// The settings to write to turn `from` (`None`: a new rule) into `to`:
/// property, value. In an order Windows accepts: ports only make sense
/// for the protocol set before them.
fn settings(from: Option<&FirewallRule>, to: &FirewallRule) -> Vec<(&'static str, Setting)> {
    let ports = matches!(to.protocol, 6 | 17);
    let protocol_changed = from.is_none_or(|from| from.protocol != to.protocol);
    let mut settings = Vec::new();
    let mut set = |property, value: Setting, changed: bool| {
        if changed {
            settings.push((property, value));
        }
    };
    macro_rules! changed {
        ($field:ident) => {
            from.is_none_or(|from| from.$field != to.$field)
        };
    }
    let any = |text: &str| Setting::Text(if text.is_empty() { "*" } else { text }.to_owned());
    set("Name", Setting::Text(to.name.clone()), changed!(name));
    set(
        "Description",
        Setting::Text(to.description.clone()),
        changed!(description),
    );
    set(
        "Grouping",
        Setting::Text(to.group.clone()),
        from.is_none() && !to.group.is_empty(),
    );
    set(
        "ApplicationName",
        Setting::Text(to.program.clone()),
        changed!(program) && !to.program.is_empty(),
    );
    // Ports have to go before a protocol that has none can be set.
    if from.is_some_and(|from| matches!(from.protocol, 6 | 17)) && protocol_changed && !ports {
        set("LocalPorts", Setting::Text("*".into()), true);
        set("RemotePorts", Setting::Text("*".into()), true);
    }
    set("Protocol", Setting::Number(to.protocol), protocol_changed);
    if ports {
        set(
            "LocalPorts",
            any(&to.local_ports),
            protocol_changed || changed!(local_ports),
        );
        set(
            "RemotePorts",
            any(&to.remote_ports),
            protocol_changed || changed!(remote_ports),
        );
    }
    set(
        "LocalAddresses",
        any(&to.local_addresses),
        changed!(local_addresses),
    );
    set(
        "RemoteAddresses",
        any(&to.remote_addresses),
        changed!(remote_addresses),
    );
    set(
        "Direction",
        Setting::Number(direction_number(to.direction)),
        changed!(direction),
    );
    set(
        "Action",
        Setting::Number(i32::from(to.allow)),
        changed!(allow),
    );
    set(
        "Profiles",
        Setting::Number(profile_mask(to.profiles)),
        changed!(profiles),
    );
    set("Enabled", Setting::Switch(to.enabled), changed!(enabled));
    settings
}

#[derive(Debug, PartialEq)]
enum Setting {
    Text(String),
    Number(i32),
    Switch(bool),
}

fn direction_number(direction: Direction) -> i32 {
    match direction {
        Direction::Inbound => NET_FW_RULE_DIR_IN.0,
        Direction::Outbound => NET_FW_RULE_DIR_OUT.0,
    }
}

fn write_rule(
    rule: &INetFwRule,
    from: Option<&FirewallRule>,
    to: &FirewallRule,
) -> windows::core::Result<()> {
    use windows::Win32::NetworkManagement::WindowsFirewall::{
        NET_FW_ACTION, NET_FW_RULE_DIRECTION,
    };
    for (property, value) in settings(from, to) {
        unsafe {
            match (property, value) {
                ("Name", Setting::Text(v)) => rule.SetName(&BSTR::from(v)),
                ("Description", Setting::Text(v)) => rule.SetDescription(&BSTR::from(v)),
                ("Grouping", Setting::Text(v)) => rule.SetGrouping(&BSTR::from(v)),
                ("ApplicationName", Setting::Text(v)) => rule.SetApplicationName(&BSTR::from(v)),
                ("LocalPorts", Setting::Text(v)) => rule.SetLocalPorts(&BSTR::from(v)),
                ("RemotePorts", Setting::Text(v)) => rule.SetRemotePorts(&BSTR::from(v)),
                ("LocalAddresses", Setting::Text(v)) => rule.SetLocalAddresses(&BSTR::from(v)),
                ("RemoteAddresses", Setting::Text(v)) => rule.SetRemoteAddresses(&BSTR::from(v)),
                ("Protocol", Setting::Number(v)) => rule.SetProtocol(v),
                ("Direction", Setting::Number(v)) => rule.SetDirection(NET_FW_RULE_DIRECTION(v)),
                ("Action", Setting::Number(v)) => rule.SetAction(NET_FW_ACTION(v)),
                ("Profiles", Setting::Number(v)) => rule.SetProfiles(v),
                ("Enabled", Setting::Switch(v)) => rule.SetEnabled(VARIANT_BOOL::from(v)),
                (property, value) => unreachable!("{property}: {value:?}"),
            }?;
        }
    }
    Ok(())
}

// The same changes as PowerShell, for when Windows asks first. The script
// uses the same COM interface, so rules come out the same.

const POLICY: &str =
    "$p=[Activator]::CreateInstance([Type]::GetTypeFromProgID('HNetCfg.FwPolicy2'))";
const NEW_RULE: &str =
    "$r=[Activator]::CreateInstance([Type]::GetTypeFromProgID('HNetCfg.FWRule'))";

fn ps_bool(on: bool) -> &'static str {
    if on { "$true" } else { "$false" }
}

fn replace_asking(remove: &[String], add: &[InboundRule]) -> io::Result<()> {
    let com = Com::init();
    let there = rule_names(&rules()?).map_err(io::Error::other)?;
    drop(com);
    let script = replace_script(&there, remove, add);
    elevated::run(&script)
}

fn replace_script(there: &[String], remove: &[String], add: &[InboundRule]) -> Script {
    let mut code = String::new();
    for name in remove {
        let count = there.iter().filter(|rule| *rule == name).count();
        if count > 0 {
            code.push_str(&format!(
                "for($i=0;$i -lt {count};$i++){{$p.Rules.Remove({})}};",
                quote(name)
            ));
        }
    }
    let mut programs: Vec<String> = add.iter().filter_map(|r| program_path(r.program)).collect();
    programs.dedup();
    for program in programs {
        code.push_str(&format!(
            "foreach($x in $p.Rules){{if($x.Direction -eq 1 -and $x.Action -eq 0 -and \
             $x.ApplicationName -ieq {}){{$x.Enabled=$false}}}};",
            quote(&program)
        ));
    }
    for rule in add {
        let (protocol, icmp, ports) = protocol_parts(rule.protocol);
        code.push_str(&format!(
            "{NEW_RULE};$r.Name={};$r.Description={};$r.Grouping='MaTools';$r.Protocol={protocol};",
            quote(&rule.name),
            quote(&described(rule))
        ));
        if let Some(icmp) = icmp {
            code.push_str(&format!("$r.IcmpTypesAndCodes={};", quote(icmp)));
        }
        if let Some(ports) = ports {
            code.push_str(&format!("$r.LocalPorts={};", quote(&ports)));
        }
        if let Some(interface) = &rule.interface {
            code.push_str(&format!("$r.Interfaces=[object[]]@({});", quote(interface)));
        }
        if let Some(program) = program_path(rule.program) {
            code.push_str(&format!("$r.ApplicationName={};", quote(&program)));
        }
        code.push_str(&format!(
            "$r.Direction=1;$r.Action=1;$r.Profiles={};$r.Enabled=$true;$p.Rules.Add($r);",
            profile_mask(rule.profiles)
        ));
    }
    let mut script = Script::new();
    if !code.is_empty() {
        script.step(
            "changing Windows Firewall rules",
            format!("{POLICY};{code}"),
        );
    }
    script
}

/// Exit code for a rule that is gone.
const RULE_GONE: u32 = 60;

fn change_asking(change: &FirewallRuleChange) -> io::Result<()> {
    let mut script = Script::new();
    script.step("changing a Windows Firewall rule", change_code(change));
    match elevated::run_for_code(&script)? {
        RULE_GONE => Err(no_such_rule()),
        code => script.outcome(code),
    }
}

fn change_code(change: &FirewallRuleChange) -> String {
    let write = |from: Option<&FirewallRule>, to: &FirewallRule| -> String {
        settings(from, to)
            .into_iter()
            .map(|(property, value)| {
                let value = match value {
                    Setting::Text(text) => quote(&text),
                    Setting::Number(number) => number.to_string(),
                    Setting::Switch(on) => ps_bool(on).to_owned(),
                };
                format!("$r.{property}={value};")
            })
            .collect()
    };
    let (wanted, code) = match change {
        FirewallRuleChange::Add(rule) => {
            return format!("{POLICY};{NEW_RULE};{}$p.Rules.Add($r)", write(None, rule));
        }
        FirewallRuleChange::Update { from, to } => (&**from, write(Some(from), to)),
        FirewallRuleChange::Enable(rule, on) => (rule, format!("$r.Enabled={}", ps_bool(*on))),
        FirewallRuleChange::Remove(rule) => {
            let name = quote(&removal_name());
            (rule, format!("$r.Name={name};$p.Rules.Remove({name})"))
        }
    };
    // As `find_rule`: by everything but whether it is enabled. PowerShell
    // reads a missing text as $null, which compares as '' in a string.
    let texts = [
        ("Name", &wanted.name),
        ("Description", &wanted.description),
        ("Grouping", &wanted.group),
        ("LocalPorts", &wanted.local_ports),
        ("RemotePorts", &wanted.remote_ports),
        ("LocalAddresses", &wanted.local_addresses),
        ("RemoteAddresses", &wanted.remote_addresses),
        ("ApplicationName", &wanted.program),
        ("ServiceName", &wanted.service),
    ];
    let mut same: String = texts
        .iter()
        .map(|(property, text)| format!("[string]$x.{property} -ceq {} -and ", quote(text)))
        .collect();
    same.push_str(&format!(
        "$x.Direction -eq {} -and $x.Action -eq {} -and $x.Protocol -eq {} -and \
         ($x.Profiles -band 7) -eq {}",
        direction_number(wanted.direction),
        i32::from(wanted.allow),
        wanted.protocol,
        profile_mask(wanted.profiles),
    ));
    format!(
        "{POLICY};$r=$null;foreach($x in $p.Rules){{if({same}){{$r=$x;break}}}};\
         if($null -eq $r){{exit {RULE_GONE}}};{code}"
    )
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
