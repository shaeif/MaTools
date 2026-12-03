// The PC's adapters as the MaTools Service reports them. Mirrors
// crates/protocol/src/ip_config.rs.

import type { ServiceClient } from '../../lib/service/client';
import { text } from '../../lib/text';

export interface Ipv4Interface {
  address: string;
  /** 24 for 255.255.255.0. */
  prefix: number;
}

export interface Adapter {
  id: string;
  /** e.g. `Ethernet`, `Wi-Fi`. */
  name: string;
  /** The hardware, e.g. `Intel(R) Wi-Fi 6 AX201`. */
  description: string;
  /** Has a working link (cable plugged in, Wi-Fi joined). */
  connected: boolean;
  speed_bps: number | null;
  mac: string | null;
  /** Gets its address from DHCP. */
  dhcp: boolean;
  /** The main address first. */
  addresses: Ipv4Interface[];
  gateway: string | null;
  dns: string[];
  /** DNS servers come from DHCP. */
  dns_automatic: boolean;
}

export interface AdaptersReply {
  adapters: Adapter[];
}

/** How an adapter gets its address. Mirrors `AddressSettings` in the protocol. */
export type AddressSettings =
  { mode: 'dhcp' } | { mode: 'static'; address: string; prefix: number; gateway: string | null };

/** The settings IP Config applies; `dns: null` is automatic (DHCP only). */
export interface Ipv4Settings {
  address: AddressSettings;
  dns: string[] | null;
}

export type AddressCheck = 'free' | 'in_use' | 'not_checked';

export const ADAPTERS = 'ip_config.adapters';
export const ADAPTERS_CHANGED = 'ip_config.adapters_changed';
export const APPLY = 'ip_config.apply';
export const RENEW = 'ip_config.renew';
export const CHECK_ADDRESS = 'ip_config.check_address';

/** The PC's adapters now. */
export async function adapters(client: ServiceClient): Promise<Adapter[]> {
  return (await client.request<AdaptersReply>(ADAPTERS)).adapters;
}

/** Changes an adapter's settings; resolves with every adapter afterwards. */
export async function apply(
  client: ServiceClient,
  adapterId: string,
  settings: Ipv4Settings,
): Promise<Adapter[]> {
  return (await client.request<AdaptersReply>(APPLY, { adapter_id: adapterId, ...settings }))
    .adapters;
}

/** Asks the DHCP server for a new lease; resolves with every adapter afterwards. */
export async function renew(client: ServiceClient, adapterId: string): Promise<Adapter[]> {
  return (await client.request<AdaptersReply>(RENEW, { adapter_id: adapterId })).adapters;
}

/** Whether another device already answers on `address` (takes a few seconds). */
export async function checkAddress(
  client: ServiceClient,
  adapterId: string,
  address: string,
): Promise<AddressCheck> {
  const reply = await client.request<{ result: AddressCheck }>(CHECK_ADDRESS, {
    adapter_id: adapterId,
    address,
  });
  return reply.result;
}

/** Calls `listener` with every adapter whenever any of them changes. */
export function onAdaptersChanged(
  client: ServiceClient,
  listener: (adapters: Adapter[]) => void,
): () => void {
  return client.onEvent((event, data) => {
    if (event === ADAPTERS_CHANGED) listener((data as AdaptersReply).adapters);
  });
}

/** `255.255.255.0` for 24. */
export function maskFromPrefix(prefix: number): string {
  const bits = prefix <= 0 ? 0 : (0xffffffff << (32 - Math.min(prefix, 32))) >>> 0;
  return [24, 16, 8, 0].map((shift) => (bits >>> shift) & 0xff).join('.');
}

/** `Connected · 1 Gbps` or `Disconnected · no link`. */
export function describeLink(adapter: Adapter): string {
  const t = text.ipConfig;
  if (!adapter.connected) return `${t.disconnected} · ${t.noLink}`;
  return `${t.connected} · ${adapter.speed_bps ? formatSpeed(adapter.speed_bps) : '—'}`;
}

/** `1 Gbps`, `2.5 Gbps`, `867 Mbps`, `10 kbps`. */
export function formatSpeed(bps: number): string {
  const units: [number, string][] = [
    [1e9, 'Gbps'],
    [1e6, 'Mbps'],
    [1e3, 'kbps'],
  ];
  for (const [size, unit] of units) {
    if (bps >= size) {
      const value = bps / size;
      const shown = value >= 100 ? Math.round(value) : Math.round(value * 10) / 10;
      return `${shown} ${unit}`;
    }
  }
  return `${bps} bps`;
}
