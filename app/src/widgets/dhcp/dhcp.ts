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
  /** Options added on the Options tab. */
  options: DhcpOption[];
  /** Addresses pinned to devices. */
  reservations: Reservation[];
  /** Answer only devices with a reservation. */
  reserved_only: boolean;
  /** Refuse wrong or unknown requests instead of staying silent. */
  authoritative: boolean;
}

export interface Reservation {
  /** `AA-BB-CC-DD-EE-FF` */
  mac: string;
  address: string;
  name: string | null;
}

/** A client's address, as the Leases tab shows it. */
export interface LeaseInfo {
  mac: string;
  address: string;
  hostname: string | null;
  /** Milliseconds since 1970. */
  expires_at: number;
  reserved: boolean;
}

export type OptionKind = 'addresses' | 'text' | 'domains' | 'routes' | 'hex';

export interface DhcpOption {
  code: number;
  kind: OptionKind;
  /** As typed; the service encodes it. */
  value: string;
}

/** The options most often added (mirrors crates/netlogic/src/dhcp/options.rs). */
export const COMMON_OPTIONS: { code: number; name: string; kind: OptionKind }[] = [
  { code: 42, name: 'NTP servers', kind: 'addresses' },
  { code: 66, name: 'TFTP server name', kind: 'text' },
  { code: 67, name: 'Boot file name', kind: 'text' },
  { code: 119, name: 'Domain search list', kind: 'domains' },
  { code: 121, name: 'Classless static routes', kind: 'routes' },
  { code: 150, name: 'TFTP server addresses', kind: 'addresses' },
  { code: 252, name: 'WPAD URL', kind: 'text' },
];

/** Codes from the Settings tab or managed by the server itself. */
export function isReserved(code: number): boolean {
  return [0, 1, 3, 6, 15, 44, 61, 255].includes(code) || (code >= 50 && code <= 59);
}

const IPV4 = /^(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)(\.(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)){3}$/;
const LABEL = /^[A-Za-z0-9_](?:[A-Za-z0-9_-]{0,61}[A-Za-z0-9_])?$/;

/** What is wrong with an option to add, or null if the service can send it. */
export function optionProblem(option: DhcpOption, others: DhcpOption[]): string | null {
  const { code, kind } = option;
  const value = option.value.trim();
  if (!Number.isInteger(code) || code < 1 || code > 254) return 'Option codes go from 1 to 254.';
  if (isReserved(code)) return `Option ${code} is set on the Settings tab or by the server.`;
  if (others.some((o) => o.code === code)) return `Option ${code} is already added.`;
  const common = COMMON_OPTIONS.find((c) => c.code === code);
  if (common && common.kind !== kind) return `Option ${code} takes ${KIND_NAMES[common.kind]}.`;
  if (value === '') return `Type a value for option ${code}.`;
  const items = value.split(/[\s,;]+/).filter((s) => s !== '');
  switch (kind) {
    case 'addresses':
      return items.every((a) => IPV4.test(a))
        ? null
        : 'Type addresses like 192.168.50.1, separated by commas.';
    case 'domains':
      return items.every((d) =>
        d
          .replace(/\.$/, '')
          .split('.')
          .every((l) => LABEL.test(l)),
      )
        ? null
        : 'Type domain names like lab.local, separated by commas.';
    case 'routes':
      return value
        .split(/[,;]/)
        .map((r) => r.trim())
        .filter((r) => r !== '')
        .every((r) => {
          const [destination, gateway, extra] = r.split(/\s+/);
          const [network, prefix] = (destination ?? '').split('/');
          return (
            extra === undefined &&
            IPV4.test(network ?? '') &&
            /^\d+$/.test(prefix ?? '') &&
            Number(prefix) <= 32 &&
            IPV4.test(gateway ?? '')
          );
        })
        ? null
        : 'Type routes like 10.1.0.0/16 192.168.50.1, separated by commas.';
    case 'hex': {
      const digits = value.replace(/[\s:-]/g, '').replace(/^0x/i, '');
      return /^([0-9a-f]{2})+$/i.test(digits) ? null : 'Type bytes in hex, like 01 0a ff.';
    }
    case 'text':
      return null;
  }
}

export const KIND_NAMES: Record<OptionKind, string> = {
  addresses: 'addresses',
  text: 'text',
  domains: 'domain names',
  routes: 'routes',
  hex: 'hex bytes',
};

export function optionName(code: number): string {
  return COMMON_OPTIONS.find((c) => c.code === code)?.name ?? `Option ${code}`;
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
  /** The device most recently given an address, while its lease lasts. */
  last_client: LeaseInfo | null;
}

export const STATE = 'dhcp.state';
export const SAVE_SETTINGS = 'dhcp.save_settings';
export const START = 'dhcp.start';
export const START_ANYWAY = 'dhcp.start_anyway';
export const STOP = 'dhcp.stop';
export const CHANGED = 'dhcp.changed';
export const LEASES = 'dhcp.leases';

/** Where another widget asks the DHCP Server widget to show a tab. */
const SHOW_KEY = 'matools.dhcp.show';
export type DhcpTab = 'settings' | 'options' | 'leases';

/** Asks the DHCP Server widget (open now or opened next) to show `tab`. */
export function askToShow(tab: DhcpTab): void {
  localStorage.setItem(SHOW_KEY, JSON.stringify({ tab, at: Date.now() }));
}

/** The tab another widget asked for in the last 10 seconds, once. */
export function takeShowRequest(): DhcpTab | undefined {
  const raw = localStorage.getItem(SHOW_KEY);
  if (!raw) return undefined;
  localStorage.removeItem(SHOW_KEY);
  try {
    const { tab, at } = JSON.parse(raw) as { tab: DhcpTab; at: number };
    return Date.now() - at < 10_000 ? tab : undefined;
  } catch {
    return undefined;
  }
}

/** Calls `listener` when another window asks to show a tab. */
export function onShowRequest(listener: (tab: DhcpTab) => void): () => void {
  const handle = (event: StorageEvent) => {
    if (event.key !== SHOW_KEY || !event.newValue) return;
    const tab = takeShowRequest();
    if (tab) listener(tab);
  };
  window.addEventListener('storage', handle);
  return () => window.removeEventListener('storage', handle);
}

export async function dhcpLeases(client: ServiceClient): Promise<LeaseInfo[]> {
  return (await client.request<{ leases: LeaseInfo[] }>(LEASES)).leases;
}

/** `7h 59m`, `12m`, `under a minute`: how long until `expiresAt`. */
export function timeLeft(expiresAt: number, now: number): string {
  const minutes = Math.floor((expiresAt - now) / 60_000);
  if (minutes < 1) return 'under a minute';
  const days = Math.floor(minutes / 1440);
  const hours = Math.floor((minutes % 1440) / 60);
  const rest = minutes % 60;
  if (days > 0) return hours > 0 ? `${days}d ${hours}h` : `${days}d`;
  if (hours > 0) return rest > 0 ? `${hours}h ${rest}m` : `${hours}h`;
  return `${rest}m`;
}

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
  options: DhcpOption[];
  reservedOnly: boolean;
  authoritative: boolean;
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
    options: settings.options.map((o) => ({ ...o })),
    reservedOnly: settings.reserved_only,
    authoritative: settings.authoritative,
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
      options: [],
      reservedOnly: false,
      authoritative: false,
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
    options: [],
    reservedOnly: false,
    authoritative: false,
  };
}

export type FormResult = { ok: true; settings: DhcpSettings } | { ok: false; problem: string };

/** The settings the form describes, or which field is wrong. */
export function readForm(
  form: DhcpForm,
  adapterId: string,
  reservations: Reservation[] = [],
): FormResult {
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
  for (const [index, option] of form.options.entries()) {
    const wrong = optionProblem(option, form.options.slice(0, index));
    if (wrong) return problem(wrong);
  }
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
      options: form.options.map((o) => ({ ...o, value: o.value.trim() })),
      reservations,
      reserved_only: form.reservedOnly,
      authoritative: form.authoritative,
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
