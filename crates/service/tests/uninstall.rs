//! Seam 1: what uninstalling does to the PC, against the fake host.

use matools_host::fake::FakeHost;
use matools_service::uninstall;

#[test]
fn uninstalling_removes_every_matools_firewall_rule_and_nothing_else() {
    let host = FakeHost::new();
    host.set_firewall_rules([
        "Remote Desktop - User Mode (TCP-In)",
        "MaTools – DHCP Server (Ethernet)",
        "File and Printer Sharing (Echo Request - ICMPv4-In)",
        "MaTools – Allow ping",
        "MaTools – Port 8080 TCP (test web server)",
    ]);

    uninstall::remove_firewall_rules(&host).expect("rules removed");

    assert_eq!(
        host.recorded_firewall_rule_removals(),
        [
            "MaTools – DHCP Server (Ethernet)",
            "MaTools – Allow ping",
            "MaTools – Port 8080 TCP (test web server)",
        ]
    );
    assert_eq!(
        host.firewall_rules(),
        [
            "Remote Desktop - User Mode (TCP-In)",
            "File and Printer Sharing (Echo Request - ICMPv4-In)",
        ]
    );
}

#[test]
fn rules_sharing_a_name_are_removed_with_one_request() {
    let host = FakeHost::new();
    host.set_firewall_rules([
        "MaTools – Allow ping",
        "Core Networking - DNS (UDP-Out)",
        "MaTools – Allow ping",
    ]);

    uninstall::remove_firewall_rules(&host).expect("rules removed");

    assert_eq!(
        host.recorded_firewall_rule_removals(),
        ["MaTools – Allow ping"]
    );
    assert_eq!(host.firewall_rules(), ["Core Networking - DNS (UDP-Out)"]);
}
