// IP Scanner: what to scan, the scan's progress and the devices found.
// Mirrors crates/protocol/src/scanner.rs.

import type { ServiceClient } from '../../lib/service/client';
import type { Adapter } from '../ip-config/adapters';

export const DEFAULT_PORTS = [21, 22, 23, 80, 139, 443, 445, 554, 3389, 8080, 9100];
export const DEFAULT_CONCURRENCY = 64;
export const MAX_CONCURRENCY = 1024;

export interface ScanSettings {
  /** Addresses, ranges and CIDR blocks as typed. */
  target: string;
  ports: number[];
  /** Addresses checked at once. */
  concurrency: number;
}

export type FoundBy = 'ping' | 'tcp';

export interface Device {
  address: string;
  /** `AA-BB-CC-DD-EE-FF`, when known. */
  mac: string | null;
  response_ms: number;
  found_by: FoundBy;
  open_ports: number[];
  /** Reverse DNS, else NetBIOS. */
  hostname: string | null;
  /** From the MAC's OUI. */
  vendor: string | null;
  /** The title of its web page. */
  web_title: string | null;
}

export interface ScanProgress {
  checked: number;
  total: number;
  found: number;
}

export interface ScanState {
  running: boolean;
  settings: ScanSettings | null;
  progress: ScanProgress;
  /** In address order. */
  devices: Device[];
  started_at: number | null;
  finished_at: number | null;
  stopped: boolean;
}

export const STATE = 'scanner.state';
export const START = 'scanner.start';
export const STOP = 'scanner.stop';
export const CHANGED = 'scanner.changed';
export const FOUND = 'scanner.found';
export const PROGRESS = 'scanner.progress';

export function scanState(client: ServiceClient): Promise<ScanState> {
  return client.request<ScanState>(STATE);
}

export function startScan(client: ServiceClient, settings: ScanSettings): Promise<ScanState> {
  return client.request<ScanState>(START, settings);
}

export function stopScan(client: ServiceClient): Promise<ScanState> {
  return client.request<ScanState>(STOP);
}

/** Follows the scanner's state, devices and progress as events arrive. */
export function onScanEvents(
  client: ServiceClient,
  listeners: {
    changed: (state: ScanState) => void;
    found: (device: Device) => void;
    progress: (progress: ScanProgress) => void;
  },
): () => void {
  return client.onEvent((event, data) => {
    if (event === CHANGED) listeners.changed(data as ScanState);
    else if (event === FOUND) listeners.found(data as Device);
    else if (event === PROGRESS) listeners.progress(data as ScanProgress);
  });
}

/** `devices` with `device` added in address order (or replaced). */
export function withDevice(devices: Device[], device: Device): Device[] {
  const others = devices.filter((d) => d.address !== device.address);
  const at = others.findIndex((d) => compareAddresses(d.address, device.address) > 0);
  return at === -1 ? [...others, device] : [...others.slice(0, at), device, ...others.slice(at)];
}

/** Orders IPv4 before IPv6, each numerically. */
export function compareAddresses(a: string, b: string): number {
  const key = (address: string) =>
    address.includes(':')
      ? `6${expandV6(address)}`
      : `4${address
          .split('.')
          .map((n) => n.padStart(3, '0'))
          .join('.')}`;
  const [ka, kb] = [key(a), key(b)];
  return ka < kb ? -1 : ka > kb ? 1 : 0;
}

function expandV6(address: string): string {
  const [head, tail = ''] = address.split('::');
  const left = head ? head.split(':') : [];
  const right = address.includes('::') && tail ? tail.split(':') : [];
  const groups = address.includes('::')
    ? [...left, ...Array(8 - left.length - right.length).fill('0'), ...right]
    : left;
  return groups.map((g) => g.padStart(4, '0')).join(':');
}

/** The subnets of the PC's connected adapters, as CIDR blocks to scan. */
export function subnets(adapters: Adapter[]): { name: string; block: string }[] {
  return adapters
    .filter((a) => a.connected)
    .flatMap((a) =>
      a.addresses
        .filter((i) => !i.address.startsWith('169.254.'))
        .map((i) => ({ name: a.name, block: `${network(i.address, i.prefix)}/${i.prefix}` })),
    );
}

function network(address: string, prefix: number): string {
  const value = address.split('.').reduce((n, part) => n * 256 + Number(part), 0);
  const mask = prefix === 0 ? 0 : (0xffffffff << (32 - prefix)) >>> 0;
  const net = (value & mask) >>> 0;
  return [24, 16, 8, 0].map((shift) => (net >>> shift) & 255).join('.');
}

/** Ports as typed: `22, 80, 8000-8010`. `null` if any part isn't a port. */
export function parsePorts(text: string): number[] | null {
  const ports = new Set<number>();
  for (const part of text.split(/[\s,;]+/).filter(Boolean)) {
    const match = /^(\d+)(?:-(\d+))?$/.exec(part);
    if (!match) return null;
    const first = Number(match[1]);
    const last = Number(match[2] ?? match[1]);
    if (first < 1 || last > 65535 || first > last) return null;
    for (let port = first; port <= last; port++) ports.add(port);
  }
  return [...ports].sort((a, b) => a - b);
}

/** `22, 80, 443` (four or more consecutive ports joined: `8000-8010`). */
export function formatPorts(ports: number[]): string {
  const parts: string[] = [];
  for (let i = 0; i < ports.length; i++) {
    let j = i;
    while (j + 1 < ports.length && ports[j + 1] === ports[j] + 1) j++;
    parts.push(j - i >= 3 ? `${ports[i]}-${ports[j]}` : ports.slice(i, j + 1).join(', '));
    i = j;
  }
  return parts.join(', ');
}

/** `<1 ms`, `2.3 ms`, `14 ms`. */
export function formatTime(ms: number): string {
  if (ms < 1) return '<1 ms';
  return ms < 10 ? `${Number(ms.toFixed(1))} ms` : `${Math.round(ms)} ms`;
}
