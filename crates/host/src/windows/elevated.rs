//! Runs a [`Script`] as administrator, once the user has said Yes to
//! Windows' prompt.

use std::io;
use std::os::windows::process::CommandExt;

use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED};
use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
use windows::Win32::UI::Shell::{
    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{HSTRING, PCWSTR, w};

use crate::elevation::{Script, declined};

/// Asks, then waits until the script has finished. An empty script does
/// nothing and asks nothing.
pub(super) fn run(script: &Script) -> io::Result<()> {
    if script.is_empty() {
        return Ok(());
    }
    script.outcome(run_for_code(script)?)
}

/// Runs the script without asking, for the service, which already is
/// administrator.
pub(super) fn run_directly(script: &Script) -> io::Result<()> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let program = super::system_tool(r"WindowsPowerShell\v1.0\powershell");
    let output = std::process::Command::new(program)
        .raw_arg(script.arguments()?)
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    script.outcome(output.status.code().unwrap_or(1) as u32)
}

/// Like [`run`], for a script whose exit code says more than whether it
/// worked.
pub(super) fn run_for_code(script: &Script) -> io::Result<u32> {
    let arguments = HSTRING::from(script.arguments()?);
    let program = super::system_tool(r"WindowsPowerShell\v1.0\powershell");
    let program = HSTRING::from(program.as_path());
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(program.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: the strings outlive the call; `hProcess` is closed below.
    if let Err(error) = unsafe { ShellExecuteExW(&mut info) } {
        if error.code() == ERROR_CANCELLED.to_hresult() {
            return Err(declined());
        }
        return Err(io::Error::other(error));
    }
    let mut code = 1u32;
    // SAFETY: `hProcess` is the started program's handle, ours to close.
    unsafe {
        WaitForSingleObject(info.hProcess, INFINITE);
        let read = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        read?;
    }
    Ok(code)
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use crate::elevation::Script;
    use crate::firewall::{
        Direction, FirewallRule, FirewallRuleChange, InboundRule, NetworkProfiles, RuleProgram,
        RuleProtocol,
    };
    use crate::routing::{RouteChange, RouteKey};
    use crate::windows::{WindowsHost, hosts_file};
    use crate::{Firewall, Fixes, Routing};

    /// Asks Windows for each change, as the Store version does; run as
    /// administrator with MATOOLS_TEST_DIRECT set, makes them as the
    /// service does.
    fn host() -> WindowsHost {
        if std::env::var_os("MATOOLS_TEST_DIRECT").is_some() {
            WindowsHost::new()
        } else {
            WindowsHost::asking()
        }
    }

    /// A name with everything PowerShell could trip over.
    const NAME: &str = "MaTools test \u{2013} it's \u{2019}$(1) `\"quoted\" \\";

    fn rule(port: &str) -> FirewallRule {
        FirewallRule {
            name: NAME.into(),
            description: "Made by a MaTools test; safe to delete".into(),
            group: String::new(),
            direction: Direction::Inbound,
            allow: true,
            enabled: false,
            protocol: 6,
            local_ports: port.into(),
            remote_ports: "*".into(),
            local_addresses: "*".into(),
            remote_addresses: "LocalSubnet".into(),
            program: String::new(),
            service: String::new(),
            profiles: NetworkProfiles::ALL,
        }
    }

    fn ours(host: &WindowsHost) -> Vec<FirewallRule> {
        let mut rules = host.windows_firewall_rules().unwrap();
        rules.retain(|r| r.name == NAME);
        rules
    }

    #[test]
    #[ignore = "changes this PC through Windows' prompt: run by hand"]
    fn firewall_rules_change_through_the_prompt() {
        let host = host();
        assert!(ours(&host).is_empty(), "left over from an earlier run");

        for port in ["58998", "58999"] {
            host.change_firewall_rule(&FirewallRuleChange::Add(rule(port)))
                .unwrap();
        }
        let added = ours(&host);
        assert_eq!(added.len(), 2);
        assert!(added.contains(&rule("58998")) && added.contains(&rule("58999")));

        let mut changed = rule("*");
        changed.protocol = 1;
        changed.local_ports = String::new();
        changed.remote_ports = String::new();
        changed.allow = false;
        host.change_firewall_rule(&FirewallRuleChange::Update {
            from: Box::new(rule("58999")),
            to: Box::new(changed),
        })
        .unwrap();
        let changed = ours(&host).into_iter().find(|r| r.protocol == 1).unwrap();
        assert!(!changed.allow);
        host.change_firewall_rule(&FirewallRuleChange::Enable(changed.clone(), true))
            .unwrap();
        assert!(ours(&host).iter().any(|r| r.enabled && r.protocol == 1));

        host.change_firewall_rule(&FirewallRuleChange::Remove(changed.clone()))
            .unwrap();
        assert_eq!(ours(&host), [rule("58998")], "the other one stays");
        let gone = host.change_firewall_rule(&FirewallRuleChange::Remove(changed));
        assert_eq!(gone.unwrap_err().kind(), std::io::ErrorKind::NotFound);
        host.change_firewall_rule(&FirewallRuleChange::Remove(rule("58998")))
            .unwrap();
        assert!(ours(&host).is_empty());
    }

    #[test]
    #[ignore = "changes this PC through Windows' prompt: run by hand"]
    fn a_servers_rules_are_recognised_once_added() {
        let host = host();
        let interface = host
            .routing_interfaces()
            .unwrap()
            .into_iter()
            .find(|i| i.adapter_id.is_some())
            .unwrap();
        let name = "MaTools test \u{2013} server";
        let rules = [58996, 58997].map(|port| InboundRule {
            name: name.into(),
            description: "Made by a MaTools test; safe to delete.".into(),
            protocol: RuleProtocol::Udp(port),
            profiles: NetworkProfiles::ALL,
            interface: Some(interface.name.clone()),
            program: Some(RuleProgram::MaTools),
        });

        assert!(!host.has_firewall_rules(&rules).unwrap());
        host.replace_firewall_rules(&[name.into()], &rules).unwrap();
        let there = host.has_firewall_rules(&rules);
        host.replace_firewall_rules(&[name.into()], &rules).unwrap();
        let count = host.firewall_rule_names().unwrap();
        host.replace_firewall_rules(&[name.into()], &[]).unwrap();

        assert!(there.unwrap());
        assert_eq!(count.iter().filter(|n| *n == name).count(), 2);
        assert!(!host.has_firewall_rules(&rules).unwrap());
    }

    #[test]
    #[ignore = "changes this PC through Windows' prompt: run by hand"]
    fn routes_change_through_the_prompt() {
        let host = host();
        let default = host
            .routes()
            .unwrap()
            .into_iter()
            .find(|r| r.key.prefix == 0)
            .expect("a default route");
        // A network kept for documentation: nothing lives there.
        let key = RouteKey {
            destination: Ipv4Addr::new(203, 0, 113, 0),
            prefix: 24,
            ..default.key
        };
        let find = || host.routes().unwrap().into_iter().find(|r| r.key == key);
        assert!(find().is_none(), "left over from an earlier run");

        for persistent in [true, false] {
            let add = RouteChange::Add {
                key: key.clone(),
                metric: 7,
                persistent,
            };
            host.change_routes(&[add]).unwrap();
            let added = find().unwrap();
            assert!(added.manual);
            assert_eq!((added.metric, added.persistent), (7, persistent));

            let set = RouteChange::SetMetric {
                key: key.clone(),
                metric: 9,
                persistent,
            };
            host.change_routes(&[set]).unwrap();
            let set = find().unwrap();
            assert_eq!((set.metric, set.persistent), (9, persistent));

            let remove = RouteChange::Remove {
                key: key.clone(),
                persistent,
            };
            host.change_routes(&[remove]).unwrap();
            assert!(find().is_none());
        }
    }

    #[test]
    #[ignore = "changes this PC through Windows' prompt: run by hand"]
    fn a_metric_can_be_set_and_made_automatic_again() {
        let host = host();
        // Loopback: its metric decides nothing.
        let loopback = || {
            let all = host.routing_interfaces().unwrap();
            all.into_iter().find(|i| i.interface == 1).unwrap()
        };
        let before = loopback();
        assert!(before.automatic_metric, "left over from an earlier run");

        host.set_routing_interface(1, before.forwarding, Some(80))
            .unwrap();
        let set = loopback();
        host.set_routing_interface(1, before.forwarding, None)
            .unwrap();

        assert_eq!((set.metric, set.automatic_metric), (80, false));
        assert_eq!(loopback(), before);
    }

    #[test]
    #[ignore = "changes this PC through Windows' prompt: run by hand"]
    fn a_hosts_file_is_backed_up_and_saved() {
        let folder = std::env::temp_dir().join(format!("matools-hosts-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("hosts"), "before").unwrap();

        let saved = hosts_file::save_asking(&folder, b"after\r\n", true);
        let hosts = std::fs::read(folder.join("hosts")).unwrap();
        let backup = std::fs::read(folder.join(crate::hosts_file::BACKUP_NAME)).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();

        assert_eq!(saved.unwrap(), Some(true));
        assert_eq!(hosts, b"after\r\n");
        assert_eq!(backup, b"before");
    }

    #[test]
    #[ignore = "changes this PC through Windows' prompt: run by hand"]
    fn fixes_run_and_a_failing_step_is_named() {
        let host = host();
        host.flush_dns().unwrap();
        host.clear_arp_cache().unwrap();

        let mut script = Script::new();
        script
            .run("ipconfig", &["/all"])
            .run("netsh", &["no-such-command"]);
        let error = super::run(&script).unwrap_err().to_string();
        assert!(error.contains("no-such-command"), "{error}");
    }
}
