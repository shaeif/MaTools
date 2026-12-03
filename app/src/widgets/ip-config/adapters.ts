// The PC's adapters as the MaTools Service reports them. Mirrors
// crates/protocol/src/ip_config.rs.

import type { ServiceClient } from '../../lib/service/client';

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

export const ADAPTERS = 'ip_config.adapters';
export const ADAPTERS_CHANGED = 'ip_config.adapters_changed';

/** The PC's adapters now. */
export async function adapters(client: ServiceClient): Promise<Adapter[]> {
  return (await client.request<AdaptersReply>(ADAPTERS)).adapters;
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
