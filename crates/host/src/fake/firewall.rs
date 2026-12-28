use std::io;

use super::FakeHost;
use crate::Firewall;
use crate::firewall::{FirewallRule, FirewallRuleChange, InboundRule, NetworkProfiles};

impl Firewall for FakeHost {
    fn windows_firewall_rules(&self) -> io::Result<Vec<FirewallRule>> {
        self.fails("windows_firewall_rules")?;
        Ok(self.state().full_rules.clone())
    }

    fn change_firewall_rule(&self, change: &FirewallRuleChange) -> io::Result<()> {
        self.fails("change_firewall_rule")?;
        let mut state = self.state();
        let rules = &mut state.full_rules;
        let position = |wanted: &FirewallRule| {
            rules
                .iter()
                .position(|rule| {
                    *wanted
                        == FirewallRule {
                            enabled: wanted.enabled,
                            ..rule.clone()
                        }
                })
                .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
        };
        match change {
            FirewallRuleChange::Add(rule) => rules.push(rule.clone()),
            FirewallRuleChange::Update { from, to } => {
                let at = position(from)?;
                rules[at] = (**to).clone();
            }
            FirewallRuleChange::Enable(rule, on) => {
                let at = position(rule)?;
                rules[at].enabled = *on;
            }
            FirewallRuleChange::Remove(rule) => {
                let at = position(rule)?;
                rules.remove(at);
            }
        }
        Ok(())
    }

    fn replace_firewall_rules(&self, remove: &[String], add: &[InboundRule]) -> io::Result<()> {
        self.fails("replace_firewall_rules")?;
        self.state().prompts += 1;
        for name in remove {
            self.remove_firewall_rules_named(name)?;
        }
        add.iter().try_for_each(|rule| self.add_firewall_rule(rule))
    }

    fn has_firewall_rules(&self, rules: &[InboundRule]) -> io::Result<bool> {
        let state = self.state();
        Ok(rules.iter().all(|rule| {
            state
                .firewall_rules
                .iter()
                .any(|(name, _)| *name == rule.name)
                && state
                    .firewall_rule_additions
                    .iter()
                    .rfind(|added| added.name == rule.name && added.protocol == rule.protocol)
                    == Some(rule)
        }))
    }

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
    /// Runs as MaTools without its service: Windows asks before changes.
    pub fn set_asks_permission(&self, asks: bool) {
        self.state().asks = asks;
    }

    pub(super) fn asks(&self) -> bool {
        self.state().asks
    }

    /// How many times firewall rules were replaced: a prompt each, where
    /// Windows asks.
    pub fn recorded_firewall_prompts(&self) -> usize {
        self.state().prompts
    }

    /// Replaces the PC's full firewall rules.
    pub fn set_windows_firewall_rules(&self, rules: Vec<FirewallRule>) {
        self.state().full_rules = rules;
    }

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
