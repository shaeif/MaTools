// Quick Actions' firewall switches and opened ports. Mirrors
// crates/protocol/src/firewall.rs.

import type { ServiceClient } from '../../lib/service/client';

export type RuleGroup = 'remote_desktop' | 'file_sharing' | 'network_discovery';
export type PortProtocol = 'tcp' | 'udp';

export interface GroupSwitch {
  group: RuleGroup;
  enabled: boolean;
}

export interface OpenPort {
  protocol: PortProtocol;
  port: number;
  /** What it is for; may be empty. */
  name: string;
}

export interface FirewallState {
  groups: GroupSwitch[];
  open_ports: OpenPort[];
}

export const MAX_PORT_NAME = 40;

export const STATE = 'firewall.state';
export const SET_GROUP = 'firewall.set_group';
export const OPEN_PORT = 'firewall.open_port';
export const CLOSE_PORT = 'firewall.close_port';
export const CHANGED = 'firewall.changed';

export function firewallState(client: ServiceClient): Promise<FirewallState> {
  return client.request<FirewallState>(STATE);
}

export function setGroup(client: ServiceClient, change: GroupSwitch): Promise<FirewallState> {
  return client.request<FirewallState>(SET_GROUP, change);
}

export function openPort(client: ServiceClient, port: OpenPort): Promise<FirewallState> {
  return client.request<FirewallState>(OPEN_PORT, port);
}

export function closePort(
  client: ServiceClient,
  port: { protocol: PortProtocol; port: number },
): Promise<FirewallState> {
  return client.request<FirewallState>(CLOSE_PORT, { protocol: port.protocol, port: port.port });
}

export function onFirewallChanged(
  client: ServiceClient,
  listener: (state: FirewallState) => void,
): () => void {
  return client.onEvent((event, data) => {
    if (event === CHANGED) listener(data as FirewallState);
  });
}

/** `TCP 8080`. */
export function portText(port: { protocol: PortProtocol; port: number }): string {
  return `${port.protocol.toUpperCase()} ${port.port}`;
}

/** A port typed in, or `undefined` if it is not 1 to 65535. */
export function parsePort(typed: string): number | undefined {
  const port = Number(typed.trim());
  return /^\d+$/.test(typed.trim()) && port >= 1 && port <= 65535 ? port : undefined;
}
