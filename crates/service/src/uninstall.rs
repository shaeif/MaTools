//! What uninstalling MaTools does besides removing the Windows service:
//! nothing MaTools created may stay behind.

use std::io;

use matools_host::Host;

/// Every firewall rule MaTools creates is named with this prefix.
pub const FIREWALL_RULE_PREFIX: &str = "MaTools – ";

/// Removes every firewall rule named "MaTools – …". Rules of other programs
/// are left alone.
pub fn remove_firewall_rules(host: &dyn Host) -> io::Result<()> {
    let mut names: Vec<String> = Vec::new();
    for name in host.firewall_rule_names()? {
        if name.starts_with(FIREWALL_RULE_PREFIX) && !names.contains(&name) {
            names.push(name);
        }
    }
    for name in names {
        host.remove_firewall_rules_named(&name)?;
        tracing::info!(rule = %name, "firewall rule removed");
    }
    Ok(())
}

/// Ends the Internet Sharing MaTools turned on and gives the shared-to
/// adapter its earlier settings back. The note of those settings is removed
/// with MaTools, so afterwards nothing could undo them. Sharing turned on
/// outside MaTools is left alone.
pub fn end_sharing(host: &dyn Host) -> io::Result<()> {
    crate::tools::sharing::end_for_uninstall(host)
}

/// Forgets the firewall rules put away when the service stopped (see
/// `kept_rules`), so installing MaTools again later doesn't reopen them.
pub fn forget_kept_rules(host: &dyn Host) {
    if let Err(error) = host.save(crate::kept_rules::DOCUMENT, "{}") {
        tracing::warn!(%error, "could not forget the kept firewall rules");
    }
}
