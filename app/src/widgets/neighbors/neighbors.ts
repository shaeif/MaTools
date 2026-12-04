// Neighbor Discovery. Mirrors crates/protocol/src/neighbors.rs.

import { csv, csvName as csvFileName } from '../../lib/csv';
import type { ServiceClient } from '../../lib/service/client';

export type Protocol = 'lldp' | 'cdp' | 'edp' | 'fdp' | 'mndp' | 'sonmp';

export interface Neighbor {
  id: string;
  mac: string;
  chassis: string | null;
  name: string | null;
  /** Short, e.g. `Gi1/0/12`. */
  port: string | null;
  /** In full, e.g. `GigabitEthernet1/0/12`. */
  port_description: string | null;
  management: string[];
  native_vlan: number | null;
  voice_vlan: number | null;
  platform: string | null;
  software: string | null;
  capabilities: string[];
  full_duplex: boolean | null;
  speed_mbps: number | null;
  poe: string | null;
  location: string | null;
  protocols: Protocol[];
  /** Milliseconds since 1970. */
  last_heard_ms: number;
  expires_ms: number;
}

export interface NeighborsState {
  /** Npcap is installed. */
  npcap: boolean;
  listening: boolean;
  adapter_id: string | null;
  protocols: Protocol[];
  neighbors: Neighbor[];
  /** This PC announces itself by LLDP while listening (needs Npcap). */
  announce: boolean;
  error: string | null;
}

export const STATE = 'neighbors.state';
export const START = 'neighbors.start';
export const STOP = 'neighbors.stop';
export const SET_PROTOCOLS = 'neighbors.set_protocols';
export const SET_ANNOUNCE = 'neighbors.set_announce';
export const CHANGED = 'neighbors.changed';

/** The protocols the widget offers, in button order. */
export const PROTOCOLS: Protocol[] = ['lldp', 'cdp', 'edp', 'fdp', 'mndp', 'sonmp'];

export function neighborsState(client: ServiceClient): Promise<NeighborsState> {
  return client.request<NeighborsState>(STATE);
}

export function startListening(client: ServiceClient, adapterId: string): Promise<NeighborsState> {
  return client.request<NeighborsState>(START, { adapter_id: adapterId });
}

export function stopListening(client: ServiceClient): Promise<NeighborsState> {
  return client.request<NeighborsState>(STOP);
}

export function setProtocols(
  client: ServiceClient,
  protocols: Protocol[],
): Promise<NeighborsState> {
  return client.request<NeighborsState>(SET_PROTOCOLS, { protocols });
}

export function setAnnounce(client: ServiceClient, on: boolean): Promise<NeighborsState> {
  return client.request<NeighborsState>(SET_ANNOUNCE, { on });
}

export function onChanged(
  client: ServiceClient,
  listener: (state: NeighborsState) => void,
): () => void {
  return client.onEvent((event, data) => {
    if (event === CHANGED) listener(data as NeighborsState);
  });
}

export function protocolName(protocol: Protocol): string {
  return protocol.toUpperCase();
}

/** `CDP and LLDP`, `LLDP, CDP and MNDP`. */
export function via(protocols: Protocol[]): string {
  const names = protocols.map(protocolName);
  if (names.length <= 1) return names.join('');
  return `${names.slice(0, -1).join(', ')} and ${names.at(-1)}`;
}

/** `Full · 1 Gbps`, `Half`, `100 Mbps`. */
export function duplexSpeed(neighbor: Neighbor): string | null {
  const parts: string[] = [];
  if (neighbor.full_duplex !== null) parts.push(neighbor.full_duplex ? 'Full' : 'Half');
  const mbps = neighbor.speed_mbps;
  if (mbps !== null) parts.push(mbps >= 1000 ? `${mbps / 1000} Gbps` : `${mbps} Mbps`);
  return parts.length ? parts.join(' · ') : null;
}

/** `12 s ago`, `2 min ago`, `1 h ago`. */
export function heardAgo(at: number, now: number): string {
  const seconds = Math.max(0, Math.floor((now - at) / 1000));
  if (seconds < 60) return `${seconds} s ago`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes} min ago`;
  return `${Math.floor(minutes / 60)} h ago`;
}

/** Seconds left before it expires, never below 0. */
export function secondsLeft(expires: number, now: number): number {
  return Math.max(0, Math.ceil((expires - now) / 1000));
}

/** How it is named: its name, else its chassis ID, else its MAC. */
export function nameOf(neighbor: Neighbor): string {
  return neighbor.name ?? neighbor.chassis ?? neighbor.mac;
}

/** The device this PC is plugged into: the first switch or router heard,
 * else the first neighbor that isn't an end device, else the first. */
export function upstream(neighbors: Neighbor[]): Neighbor | null {
  const has = (n: Neighbor, kinds: string[]) => n.capabilities.some((c) => kinds.includes(c));
  return (
    neighbors.find((n) => has(n, ['Switch', 'Router'])) ??
    neighbors.find((n) => !has(n, ['Phone', 'Station', 'Host'])) ??
    neighbors[0] ??
    null
  );
}

/** The address its web interface is on: its first IPv4 management address,
 * else its first one. */
export function webAddress(neighbor: Neighbor): string | null {
  return neighbor.management.find((a) => !a.includes(':')) ?? neighbor.management[0] ?? null;
}

/** What is known about it, as labelled lines to paste into a ticket. */
export function summary(neighbor: Neighbor): string {
  const lines: [string, string | null][] = [
    ['Port', neighbor.port_description ?? neighbor.port],
    ['Management IP', neighbor.management.join(', ') || null],
    ['Native VLAN', neighbor.native_vlan === null ? null : String(neighbor.native_vlan)],
    ['Voice VLAN', neighbor.voice_vlan === null ? null : String(neighbor.voice_vlan)],
    ['Platform', neighbor.platform],
    ['Software', neighbor.software],
    ['Capabilities', neighbor.capabilities.join(', ') || null],
    ['Duplex / speed', duplexSpeed(neighbor)],
    ['PoE', neighbor.poe],
    ['Location', neighbor.location],
    ['MAC', neighbor.mac],
  ];
  return [
    `${nameOf(neighbor)} (via ${via(neighbor.protocols)})`,
    ...lines.filter(([, value]) => value !== null).map(([label, value]) => `${label}: ${value}`),
  ].join('\n');
}

const CSV_COLUMNS = [
  'Name',
  'Port',
  'Port description',
  'Management IP',
  'Native VLAN',
  'Voice VLAN',
  'Platform',
  'Software',
  'Capabilities',
  'Duplex / speed',
  'PoE',
  'Location',
  'MAC',
  'Heard by',
];

/** The neighbors as CSV for Excel. */
export function toCsv(neighbors: Neighbor[]): string {
  return csv([
    CSV_COLUMNS,
    ...neighbors.map((n) => [
      nameOf(n),
      n.port ?? '',
      n.port_description ?? '',
      n.management.join(' '),
      n.native_vlan === null ? '' : String(n.native_vlan),
      n.voice_vlan === null ? '' : String(n.voice_vlan),
      n.platform ?? '',
      n.software ?? '',
      n.capabilities.join(', '),
      duplexSpeed(n) ?? '',
      n.poe ?? '',
      n.location ?? '',
      n.mac,
      via(n.protocols),
    ]),
  ]);
}

/** `neighbors-2026-12-04-0631.csv`, from the local time `at`. */
export function csvName(at: Date): string {
  return csvFileName('neighbors', at);
}
