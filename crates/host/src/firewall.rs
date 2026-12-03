//! Windows Firewall rules.
//!
//! Rules are identified by their name as shown in Windows Firewall. MaTools
//! names every rule it creates "MaTools – …".

use std::io;

pub trait Firewall {
    /// The names of every firewall rule on the PC, in the order Windows lists
    /// them. A name appears once per rule, so it can repeat.
    fn firewall_rule_names(&self) -> io::Result<Vec<String>>;

    /// Removes every firewall rule with exactly this name. Removing a name
    /// that has no rules is not an error.
    fn remove_firewall_rules_named(&self, name: &str) -> io::Result<()>;
}
