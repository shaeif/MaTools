use std::io;

use super::FakeHost;
use crate::Firewall;
use crate::firewall::{InboundRule, NetworkProfiles};

impl Firewall for FakeHost {
    fn firewall_rule_names(&self) -> io::Result<Vec<String>> {
        Ok(self.firewall_rules())
    }

    fn remove_firewall_rules_named(&self, name: &str) -> io::Result<()> {
        let mut state = self.state();
        state.firewall_rules.retain(|(rule, _)| rule != name);
        state.firewall_rule_removals.push(name.to_string());
        Ok(())
    }

    fn add_firewall_rule(&self, rule: &InboundRule) -> io::Result<()> {
        let mut state = self.state();
        state
            .firewall_rules
            .push((rule.name.clone(), rule.profiles));
        state.firewall_rule_additions.push(rule.clone());
        Ok(())
    }

    fn firewall_rule_profiles(&self, name: &str) -> io::Result<Option<NetworkProfiles>> {
        Ok(self
            .state()
            .firewall_rules
            .iter()
            .filter(|(rule, _)| rule == name)
            .map(|(_, profiles)| *profiles)
            .reduce(NetworkProfiles::union))
    }
}

impl FakeHost {
    /// Replaces the PC's firewall rules with rules of these names, for every
    /// Network profile.
    pub fn set_firewall_rules<S: Into<String>>(&self, names: impl IntoIterator<Item = S>) {
        self.state().firewall_rules = names
            .into_iter()
            .map(|name| (name.into(), NetworkProfiles::ALL))
            .collect();
    }

    /// The names of the firewall rules on the PC now.
    pub fn firewall_rules(&self) -> Vec<String> {
        self.state()
            .firewall_rules
            .iter()
            .map(|(name, _)| name.clone())
            .collect()
    }

    /// Every name the service asked to remove rules for, in order.
    pub fn recorded_firewall_rule_removals(&self) -> Vec<String> {
        self.state().firewall_rule_removals.clone()
    }

    /// Every rule the service added, in order.
    pub fn recorded_firewall_rule_additions(&self) -> Vec<InboundRule> {
        self.state().firewall_rule_additions.clone()
    }
}
