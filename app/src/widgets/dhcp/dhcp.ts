// DHCP Server: its settings and state. Mirrors crates/protocol/src/dhcp.rs.

import type { ServiceClient } from '../../lib/service/client';
import type { Adapter } from '../ip-config/adapters';
import { maskFromPrefix } from '../ip-config/adapters';
import { parseIpv4, parseMask } from '../ip-config/form';

export interface DhcpSettings {
  adapter_id: string;
  pool_start: string;
  pool_end: string;
  /** 24 for 255.255.255.0. */
  prefix: number;
  lease_seconds: number;
  router: string | null;
  dns: string[];
  domain: string | null;
  wins: string | null;
}

export interface DhcpState {
  running: boolean;
  /** `null` until first saved. */
  settings: DhcpSettings | null;
  /** This PC's address the server answers from, while running. */
  address: string | null;
  active_leases: number;
  /** A Foreign DHCP server that answered the check, so the server didn't start. */
  foreign_server: string | null;
}

export const STATE = 'dhcp.state';
export const SAVE_SETTINGS = 'dhcp.save_settings';
export const START = 'dhcp.start';
export const START_ANYWAY = 'dhcp.start_anyway';
export const STOP = 'dhcp.stop';
export const CHANGED = 'dhcp.changed';

export function dhcpState(client: ServiceClient): Promise<DhcpState> {
  return client.request<DhcpState>(STATE);
}

export function saveSettings(client: ServiceClient, settings: DhcpSettings): Promise<DhcpState> {
  return client.request<DhcpState>(SAVE_SETTINGS, settings);
}

export function startDhcp(client: ServiceClient): Promise<DhcpState> {
  return client.request<DhcpState>(START);
}

/** Starts without checking for a Foreign DHCP server. */
export function startDhcpAnyway(client: ServiceClient): Promise<DhcpState> {
  return client.request<DhcpState>(START_ANYWAY);
}

export function stopDhcp(client: ServiceClient): Promise<DhcpState> {
  return client.request<DhcpState>(STOP);
}

export function onDhcpChanged(
  client: ServiceClient,
  listener: (state: DhcpState) => void,
): () => void {
  return client.onEvent((event, data) => {
    if (event === CHANGED) listener(data as DhcpState);
  });
}

/** The Settings tab as typed. */
export interface DhcpForm {
  poolStart: string;
  poolEnd: string;
  mask: string;
  lease: string;
  router: string;
  dns: string;
  domain: string;
  wins: string;
}

export function formFromSettings(settings: DhcpSettings): DhcpForm {
  return {
    poolStart: settings.pool_start,
    poolEnd: settings.pool_end,
    mask: maskFromPrefix(settings.prefix),
    lease: formatLease(settings.lease_seconds),
    router: settings.router ?? '',
    dns: settings.dns.join(', '),
    domain: settings.domain ?? '',
    wins: settings.wins ?? '',
  };
}

const toNumber = (address: string) =>
  address.split('.').reduce((n, part) => n * 256 + Number(part), 0);
const toAddress = (n: number) => [24, 16, 8, 0].map((shift) => (n >>> shift) & 0xff).join('.');

/**
 * A starting point for serving on `adapter`: addresses .100 to .200 of its
 * network (or as much of a small subnet as fits), 8 hour leases, this PC
 * as the router, and the adapter's own DNS servers.
 */
export function defaultForm(adapter: Adapter | undefined): DhcpForm {
  const main = adapter?.addresses[0];
  if (!main) {
    return {
      poolStart: '',
      poolEnd: '',
      mask: '255.255.255.0',
      lease: '8h',
      router: '',
      dns: '',
      domain: '',
      wins: '',
    };
  }
  const prefix = main.prefix;
  const size = 2 ** (32 - prefix);
  const network = (toNumber(main.address) & (prefix === 0 ? 0 : ~(size - 1))) >>> 0;
  const [first, last] = size >= 256 ? [100, 200] : [Math.max(2, size / 2), size - 2];
  return {
    poolStart: toAddress(network + first),
    poolEnd: toAddress(network + last),
    mask: maskFromPrefix(prefix),
    lease: '8h',
    router: main.address,
    dns: adapter.dns.join(', '),
    domain: '',
    wins: '',
  };
}

export type FormResult = { ok: true; settings: DhcpSettings } | { ok: false; problem: string };

/** The settings the form describes, or which field is wrong. */
export function readForm(form: DhcpForm, adapterId: string): FormResult {
  const problem = (text: string): FormResult => ({ ok: false, problem: text });
  const poolStart = parseIpv4(form.poolStart);
  if (!poolStart) return problem('Type the pool start as an address, like 192.168.50.100.');
  const poolEnd = parseIpv4(form.poolEnd);
  if (!poolEnd) return problem('Type the pool end as an address, like 192.168.50.200.');
  const prefix = parseMask(form.mask);
  if (prefix === null || prefix < 1 || prefix > 30)
    return problem('Type the subnet mask like 255.255.255.0 or /24.');
  if (toNumber(poolEnd) < toNumber(poolStart)) return problem('The pool ends before it starts.');
  const lease = parseLease(form.lease);
  if (lease === null) return problem('Type the lease time like 8h, 1d or 30m.');
  if (lease < 60) return problem('Leases last at least a minute.');
  const optional = (typed: string): string | null | undefined => {
    if (typed.trim() === '') return null;
    return parseIpv4(typed) ?? undefined;
  };
  const router = optional(form.router);
  if (router === undefined) return problem('Type the router as an address, or leave it empty.');
  const dns: string[] = [];
  for (const typed of form.dns.split(/[\s,;]+/).filter((s) => s !== '')) {
    const address = parseIpv4(typed);
    if (!address) return problem('Type DNS servers as addresses separated by commas.');
    dns.push(address);
  }
  const wins = optional(form.wins);
  if (wins === undefined) return problem('Type the WINS server as an address, or leave it empty.');
  const domain = form.domain.trim();
  return {
    ok: true,
    settings: {
      adapter_id: adapterId,
      pool_start: poolStart,
      pool_end: poolEnd,
      prefix,
      lease_seconds: lease,
      router,
      dns,
      domain: domain === '' ? null : domain,
      wins,
    },
  };
}

const UNITS: Record<string, number> = { s: 1, m: 60, h: 3600, d: 86400 };

/** Seconds from `8h`, `1d 12h`, `30m` or `90s`; null if it isn't one. */
export function parseLease(typed: string): number | null {
  const parts = typed
    .trim()
    .toLowerCase()
    .match(/\d+\s*[smhd]/g);
  if (!parts || parts.join('').replace(/\s/g, '') !== typed.trim().toLowerCase().replace(/\s/g, ''))
    return null;
  return parts.reduce(
    (total, part) => total + parseInt(part, 10) * UNITS[part.trim().slice(-1)],
    0,
  );
}

/** `8h`, `1d 12h`, `30m`. */
export function formatLease(seconds: number): string {
  const parts: string[] = [];
  let rest = seconds;
  for (const [unit, size] of [
    ['d', 86400],
    ['h', 3600],
    ['m', 60],
    ['s', 1],
  ] as const) {
    if (rest >= size) {
      parts.push(`${Math.floor(rest / size)}${unit}`);
      rest %= size;
    }
  }
  return parts.join(' ') || '0s';
}

/** `Serving 192.168.50.100 – 200`: the pool with the end shortened. */
export function poolSummary(settings: DhcpSettings): string {
  const start = settings.pool_start.split('.');
  const end = settings.pool_end.split('.');
  const same = start.slice(0, 3).join('.') === end.slice(0, 3).join('.');
  return `${settings.pool_start} – ${same ? end[3] : settings.pool_end}`;
}
