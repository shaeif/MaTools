use std::io;

use super::FakeHost;
use crate::Firewall;

impl Firewall for FakeHost {
    fn firewall_rule_names(&self) -> io::Result<Vec<String>> {
        Ok(self.state().firewall_rules.clone())
    }

    fn remove_firewall_rules_named(&self, name: &str) -> io::Result<()> {
        let mut state = self.state();
        state.firewall_rules.retain(|rule| rule != name);
        state.firewall_rule_removals.push(name.to_string());
        Ok(())
    }
}

impl FakeHost {
    /// Replaces the PC's firewall rules with rules of these names.
    pub fn set_firewall_rules<S: Into<String>>(&self, names: impl IntoIterator<Item = S>) {
        self.state().firewall_rules = names.into_iter().map(Into::into).collect();
    }

    /// The names of the firewall rules on the PC now.
    pub fn firewall_rules(&self) -> Vec<String> {
        self.state().firewall_rules.clone()
    }

    /// Every name the service asked to remove rules for, in order.
    pub fn recorded_firewall_rule_removals(&self) -> Vec<String> {
        self.state().firewall_rule_removals.clone()
    }
}
