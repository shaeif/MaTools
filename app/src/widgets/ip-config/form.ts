// The IP Config form: what the technician typed, and whether it can be
// applied. The service checks again (crates/netlogic/src/subnet.rs); this
// is so Apply can be disabled with a reason before anything is sent.

import { text } from '../../lib/text';
import { maskFromPrefix, type Adapter, type Ipv4Settings } from './adapters';

export interface AddressForm {
  mode: 'dhcp' | 'static';
  ip: string;
  mask: string;
  gateway: string;
  /** DNS from DHCP. Only possible in DHCP mode. */
  dnsAutomatic: boolean;
  dns1: string;
  dns2: string;
}

/** The form showing an adapter's settings as they are. */
export function formFor(adapter: Adapter): AddressForm {
  const main = adapter.addresses[0];
  return {
    mode: adapter.dhcp ? 'dhcp' : 'static',
    ip: main?.address ?? '',
    mask: main ? maskFromPrefix(main.prefix) : '',
    gateway: adapter.gateway ?? '',
    dnsAutomatic: adapter.dhcp && adapter.dns_automatic,
    dns1: adapter.dns[0] ?? '',
    dns2: adapter.dns[1] ?? '',
  };
}

export type FormResult = { ok: true; settings: Ipv4Settings } | { ok: false; problem: string };

/** The settings to send, or the first problem to show. */
export function readForm(form: AddressForm): FormResult {
  const problems = text.ipConfig.problems;
  const fail = (problem: string): FormResult => ({ ok: false, problem });

  let dns: string[] | null = null;
  if (form.mode === 'static' || !form.dnsAutomatic) {
    const typed = [form.dns1, form.dns2].map((d) => d.trim()).filter(Boolean);
    const servers = typed.map(parseIpv4);
    if (servers.some((s) => s === null || !isHostAddress(s))) return fail(problems.dns);
    if (form.mode === 'dhcp' && servers.length === 0) return fail(problems.dnsNeeded);
    dns = servers as string[];
  }
  if (form.mode === 'dhcp') return { ok: true, settings: { address: { mode: 'dhcp' }, dns } };

  const address = parseIpv4(form.ip);
  if (address === null) return fail(problems.address);
  const prefix = parseMask(form.mask);
  if (prefix === null || prefix === 0) return fail(problems.mask);
  if (!isHostAddress(address)) return fail(problems.notHost(address));
  if (prefix <= 30) {
    if (toNumber(address) === network(address, prefix)) return fail(problems.network(address));
    if (toNumber(address) === broadcast(address, prefix)) return fail(problems.broadcast(address));
  }
  let gateway: string | null = null;
  if (form.gateway.trim()) {
    gateway = parseIpv4(form.gateway);
    if (gateway === null || !isHostAddress(gateway)) return fail(problems.gateway);
    if (gateway === address) return fail(problems.gatewayIsAddress);
    if (prefix < 32 && network(gateway, prefix) !== network(address, prefix)) {
      const subnet = `${fromNumber(network(address, prefix))}/${prefix}`;
      return fail(problems.gatewayOutside(gateway, subnet));
    }
  }
  return {
    ok: true,
    settings: { address: { mode: 'static', address, prefix, gateway }, dns: dns ?? [] },
  };
}

/** `192.168.1.10` (leading zeros dropped), or null if it isn't one. */
export function parseIpv4(typed: string): string | null {
  const parts = typed.trim().split('.');
  if (parts.length !== 4 || !parts.every((p) => /^\d{1,3}$/.test(p) && Number(p) <= 255)) {
    return null;
  }
  return parts.map(Number).join('.');
}

/** A prefix from `255.255.255.0`, `24` or `/24`, or null. */
export function parseMask(typed: string): number | null {
  const trimmed = typed.trim().replace(/^\//, '');
  if (/^\d{1,2}$/.test(trimmed)) {
    const prefix = Number(trimmed);
    return prefix <= 32 ? prefix : null;
  }
  const mask = parseIpv4(trimmed);
  if (mask === null) return null;
  const bits = toNumber(mask);
  const prefix = Math.clz32(~bits >>> 0);
  return maskNumber(prefix) === bits ? prefix : null;
}

/**
 * An address for the form's subnet that the latest IP Scanner scan tried
 * and got no answer from (so is likely free): the lowest such address that
 * isn't the subnet's own, the gateway or the one typed. `null` if the scan
 * didn't cover the subnet or the form has no valid address and mask.
 */
export function freeAddress(
  form: AddressForm,
  scan: { unanswered: string[]; devices: { address: string }[] } | undefined,
): string | null {
  const ip = parseIpv4(form.ip);
  const prefix = parseMask(form.mask);
  if (!scan || ip === null || prefix === null || prefix > 30) return null;
  const net = network(ip, prefix);
  const last = broadcast(ip, prefix);
  const taken = new Set([ip, parseIpv4(form.gateway), ...scan.devices.map((d) => d.address)]);
  const free = scan.unanswered
    .filter((a) => parseIpv4(a) === a && !taken.has(a))
    .map(toNumber)
    .filter((n) => n > net && n < last && (n & maskNumber(prefix)) >>> 0 === net)
    .sort((a, b) => a - b);
  return free.length ? fromNumber(free[0]) : null;
}

function isHostAddress(address: string): boolean {
  const first = Number(address.split('.')[0]);
  return address !== '0.0.0.0' && first !== 127 && first < 224;
}

function toNumber(address: string): number {
  return address.split('.').reduce((n, part) => n * 256 + Number(part), 0) >>> 0;
}

function fromNumber(n: number): string {
  return [24, 16, 8, 0].map((shift) => (n >>> shift) & 0xff).join('.');
}

function maskNumber(prefix: number): number {
  return prefix === 0 ? 0 : (0xffffffff << (32 - prefix)) >>> 0;
}

function network(address: string, prefix: number): number {
  return (toNumber(address) & maskNumber(prefix)) >>> 0;
}

function broadcast(address: string, prefix: number): number {
  return (network(address, prefix) | ~maskNumber(prefix)) >>> 0;
}

/** The form filled in from saved settings (a Preset), keeping typed DNS if it has none. */
export function formFromSettings(settings: Ipv4Settings, current: AddressForm): AddressForm {
  const dns = settings.dns ?? [];
  if (settings.address.mode === 'dhcp') {
    return {
      ...current,
      mode: 'dhcp',
      dnsAutomatic: settings.dns === null,
      dns1: settings.dns === null ? current.dns1 : (dns[0] ?? ''),
      dns2: settings.dns === null ? current.dns2 : (dns[1] ?? ''),
    };
  }
  return {
    mode: 'static',
    ip: settings.address.address,
    mask: maskFromPrefix(settings.address.prefix),
    gateway: settings.address.gateway ?? '',
    dnsAutomatic: false,
    dns1: dns[0] ?? '',
    dns2: dns[1] ?? '',
  };
}
