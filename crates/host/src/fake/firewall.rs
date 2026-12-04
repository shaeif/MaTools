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

    fn rule_group_enabled(&self, group: &str, profiles: NetworkProfiles) -> io::Result<bool> {
        let on = self.group_profiles(group);
        Ok((!profiles.domain || on.domain)
            && (!profiles.private || on.private)
            && (!profiles.public || on.public))
    }

    fn enable_rule_group(
        &self,
        group: &str,
        profiles: NetworkProfiles,
        enabled: bool,
    ) -> io::Result<()> {
        self.fails("enable_rule_group")?;
        let mut on = self.group_profiles(group);
        let change = |now: &mut bool, asked: bool| {
            if asked {
                *now = enabled;
            }
        };
        change(&mut on.domain, profiles.domain);
        change(&mut on.private, profiles.private);
        change(&mut on.public, profiles.public);
        let mut state = self.state();
        state.rule_groups.insert(group.to_string(), on);
        state
            .rule_group_changes
            .push((group.to_string(), profiles, enabled));
        Ok(())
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

    /// The profiles a group of Windows' rules is enabled on.
    pub fn set_rule_group(&self, group: &str, profiles: NetworkProfiles) {
        self.state().rule_groups.insert(group.to_string(), profiles);
    }

    /// The profiles a group of Windows' rules is enabled on now.
    pub fn group_profiles(&self, group: &str) -> NetworkProfiles {
        self.state()
            .rule_groups
            .get(group)
            .copied()
            .unwrap_or_default()
    }

    /// Every rule group change: group, profiles, enabled.
    pub fn recorded_rule_group_changes(&self) -> Vec<(String, NetworkProfiles, bool)> {
        self.state().rule_group_changes.clone()
    }

    /// Every rule the service added, in order.
    pub fn recorded_firewall_rule_additions(&self) -> Vec<InboundRule> {
        self.state().firewall_rule_additions.clone()
    }
}
