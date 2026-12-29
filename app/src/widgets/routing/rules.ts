// Windows Firewall's rules. Mirrors `Rule` and its requests in
// crates/protocol/src/firewall.rs.

import type { ServiceClient } from '../../lib/service/client';

export const RULES = 'firewall.rules';
export const ADD_RULE = 'firewall.add_rule';
export const UPDATE_RULE = 'firewall.update_rule';
export const ENABLE_RULE = 'firewall.enable_rule';
export const REMOVE_RULE = 'firewall.remove_rule';
export const REMOVE_IDLE = 'firewall.remove_idle_rules';

export interface Rule {
  name: string;
  description: string;
  group: string;
  direction: 'inbound' | 'outbound';
  allow: boolean;
  enabled: boolean;
  /** IP protocol number; 256 for any. */
  protocol: number;
  local_ports: string;
  remote_ports: string;
  local_addresses: string;
  remote_addresses: string;
  program: string;
  service: string;
  profiles: { domain: boolean; private: boolean; public: boolean };
}

export interface RulesReply {
  rules: Rule[];
  /** Names of rules kept for MaTools' servers that aren't running. */
  idle?: string[];
}

export const readRules = (client: ServiceClient) => client.request<RulesReply>(RULES);
export const addRule = (client: ServiceClient, rule: Rule) =>
  client.request<RulesReply>(ADD_RULE, rule);
export const updateRule = (client: ServiceClient, from: Rule, to: Rule) =>
  client.request<RulesReply>(UPDATE_RULE, { from, to });
export const enableRule = (client: ServiceClient, rule: Rule, enabled: boolean) =>
  client.request<RulesReply>(ENABLE_RULE, { rule, enabled });
export const removeRule = (client: ServiceClient, rule: Rule) =>
  client.request<RulesReply>(REMOVE_RULE, rule);
export const removeIdleRules = (client: ServiceClient) => client.request<RulesReply>(REMOVE_IDLE);

/** Rules that came with Windows can only be switched on and off. */
export const builtIn = (rule: Rule) => rule.group.startsWith('@');

export const hasPorts = (protocol: number) => protocol === 6 || protocol === 17;

/** `*` is Windows' word for any; the form shows an empty field instead. */
export const shown = (value: string) => (value === '*' ? '' : value);

export function newRule(): Rule {
  return {
    name: '',
    description: '',
    group: '',
    direction: 'inbound',
    allow: true,
    enabled: true,
    protocol: 6,
    local_ports: '',
    remote_ports: '',
    local_addresses: '',
    remote_addresses: '',
    program: '',
    service: '',
    profiles: { domain: true, private: true, public: false },
  };
}

/** The rules that match what was typed and chosen, in Windows' order. */
export function matching(
  rules: Rule[],
  typed: string,
  direction: '' | Rule['direction'],
  onlyOn: boolean,
): Rule[] {
  const words = typed.trim().toLowerCase();
  return rules.filter(
    (rule) =>
      (direction === '' || rule.direction === direction) &&
      (!onlyOn || rule.enabled) &&
      (words === '' ||
        [rule.name, rule.local_ports, rule.remote_ports, rule.remote_addresses, rule.program].some(
          (value) => value.toLowerCase().includes(words),
        )),
  );
}
