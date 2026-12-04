// Wi-Fi: the connection, the networks around and the saved password.
// Mirrors crates/protocol/src/wifi.rs.

import type { ServiceClient } from '../../lib/service/client';

export type Security =
  | 'open'
  | 'wep'
  | 'wpa_personal'
  | 'wpa_enterprise'
  | 'wpa2_personal'
  | 'wpa2_enterprise'
  | 'wpa3_personal'
  | 'wpa3_enterprise'
  | 'enhanced_open'
  | 'other';

export interface Connection {
  ssid: string;
  /** 0–100. */
  signal: number;
  frequency_mhz: number | null;
  channel: number | null;
  width_mhz: number | null;
  link_mbps: number;
  security: Security;
  /** 4 (802.11n) to 7 (802.11be). */
  generation: number | null;
}

export interface Network {
  /** Empty for a hidden network. */
  ssid: string;
  signal: number;
  frequency_mhz: number;
  channel: number;
  security: Security | null;
  connected: boolean;
}

export interface WifiState {
  /** `null` when the PC has no Wi-Fi adapter. */
  adapter: string | null;
  connection: Connection | null;
  networks: Network[];
}

export const STATE = 'wifi.state';
export const SCAN = 'wifi.scan';
export const PASSWORD = 'wifi.password';
export const DISCONNECT = 'wifi.disconnect';
export const CHANGED = 'wifi.changed';

export function wifiState(client: ServiceClient): Promise<WifiState> {
  return client.request<WifiState>(STATE);
}

export function scan(client: ServiceClient): Promise<WifiState> {
  return client.request<WifiState>(SCAN);
}

export function disconnect(client: ServiceClient): Promise<WifiState> {
  return client.request<WifiState>(DISCONNECT);
}

export async function savedPassword(client: ServiceClient): Promise<string | null> {
  return (await client.request<{ ssid: string; password: string | null }>(PASSWORD)).password;
}

export function onChanged(client: ServiceClient, listener: (state: WifiState) => void): () => void {
  return client.onEvent((event, data) => {
    if (event === CHANGED) listener(data as WifiState);
  });
}

/** `2.4 GHz`, `5 GHz` or `6 GHz`. */
export function band(frequencyMhz: number): string {
  if (frequencyMhz < 3000) return '2.4 GHz';
  if (frequencyMhz < 5925) return '5 GHz';
  return '6 GHz';
}

/** Signal as 0–4 bars. */
export function bars(signal: number): number {
  if (signal >= 75) return 4;
  if (signal >= 50) return 3;
  if (signal >= 25) return 2;
  return signal > 0 ? 1 : 0;
}

const SECURITY: Record<Security, [string, string]> = {
  open: ['Open', 'Open'],
  wep: ['WEP', 'WEP'],
  wpa_personal: ['WPA-Personal', 'WPA'],
  wpa_enterprise: ['WPA-Enterprise', 'WPA'],
  wpa2_personal: ['WPA2-Personal', 'WPA2'],
  wpa2_enterprise: ['WPA2-Enterprise', 'WPA2'],
  wpa3_personal: ['WPA3-Personal', 'WPA3'],
  wpa3_enterprise: ['WPA3-Enterprise', 'WPA3'],
  enhanced_open: ['Enhanced Open', 'OWE'],
  other: ['Other', '—'],
};

/** `WPA3-Personal`. */
export function securityName(security: Security): string {
  return SECURITY[security][0];
}

/** `WPA3`, for the list. */
export function securityShort(security: Security | null): string {
  return security ? SECURITY[security][1] : '—';
}

/** The 2.4 GHz channels that don't overlap each other. */
const CLEAR_CHANNELS = [1, 6, 11];

export interface CrowdedChannel {
  channel: number;
  /** Networks on exactly that channel. */
  count: number;
  /** At most two of 1, 6 and 11 overlapped by fewer networks than are on `channel`. */
  clearer: number[];
}

/**
 * The busiest 2.4 GHz channel, when three or more networks share it, and
 * which of the non-overlapping channels would be clearer.
 */
export function crowdedChannel(networks: Network[]): CrowdedChannel | null {
  const slow = networks.filter((n) => n.frequency_mhz < 3000);
  const counts = new Map<number, number>();
  for (const n of slow) counts.set(n.channel, (counts.get(n.channel) ?? 0) + 1);
  let busiest: [number, number] | undefined;
  for (const [channel, count] of counts) {
    if (!busiest || count > busiest[1] || (count === busiest[1] && channel < busiest[0])) {
      busiest = [channel, count];
    }
  }
  if (!busiest || busiest[1] < 3) return null;
  // Channels closer than 5 apart overlap (each is 20 MHz wide, 5 MHz apart).
  const overlapping = (channel: number) =>
    slow.filter((n) => Math.abs(n.channel - channel) < 5).length;
  const [channel, count] = busiest;
  const clearer = CLEAR_CHANNELS.filter((c) => c !== channel && overlapping(c) < count)
    .sort((a, b) => overlapping(a) - overlapping(b) || a - b)
    .slice(0, 2)
    .sort((a, b) => a - b);
  return { channel, count, clearer };
}
