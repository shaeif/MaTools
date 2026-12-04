// Traffic: each adapter's speeds every second and today's totals. Mirrors
// crates/protocol/src/traffic.rs.

import type { ServiceClient } from '../../lib/service/client';
import type { Adapter } from '../ip-config/adapters';

export interface Speeds {
  received_bps: number;
  sent_bps: number;
}

export interface AdapterSample {
  adapter_id: string;
  /** The last second's speeds; null until two samples are in. */
  now: Speeds | null;
  received_today: number;
  sent_today: number;
}

export interface AdapterTraffic extends AdapterSample {
  /** Oldest first, at most HISTORY. */
  history: Speeds[];
}

export interface TrafficState {
  adapters: AdapterTraffic[];
}

export const HISTORY = 60;
export const STATE = 'traffic.state';
export const PUBLIC_IP = 'traffic.public_ip';
export const SAMPLE = 'traffic.sample';

export function trafficState(client: ServiceClient): Promise<TrafficState> {
  return client.request<TrafficState>(STATE);
}

export async function publicIp(client: ServiceClient): Promise<string> {
  return (await client.request<{ address: string }>(PUBLIC_IP)).address;
}

export function onSample(
  client: ServiceClient,
  listener: (adapters: AdapterSample[]) => void,
): () => void {
  return client.onEvent((event, data) => {
    if (event === SAMPLE) listener((data as { adapters: AdapterSample[] }).adapters);
  });
}

/** Adds a second's sample to each adapter's last minute. */
export function withSample(
  known: Record<string, AdapterTraffic>,
  samples: AdapterSample[],
): Record<string, AdapterTraffic> {
  const next: Record<string, AdapterTraffic> = {};
  for (const sample of samples) {
    const history = [...(known[sample.adapter_id]?.history ?? [])];
    if (sample.now) history.push(sample.now);
    next[sample.adapter_id] = { ...sample, history: history.slice(-HISTORY) };
  }
  return next;
}

/** The adapter to watch first: a connected one with a gateway, else connected, else the first. */
export function firstChoice(adapters: Adapter[]): Adapter | undefined {
  return (
    adapters.find((a) => a.connected && a.gateway) ??
    adapters.find((a) => a.connected) ??
    adapters[0]
  );
}

/** `12.4 Mbps` as its number and unit. */
export function rate(bps: number): { value: string; unit: string } {
  const units: [number, string][] = [
    [1e9, 'Gbps'],
    [1e6, 'Mbps'],
    [1e3, 'kbps'],
  ];
  for (const [size, unit] of units) {
    if (bps >= size) return { value: short(bps / size), unit };
  }
  return { value: String(Math.round(bps)), unit: 'bps' };
}

/** `3.82 GB`, `412 MB`, `0 B`. */
export function bytes(count: number): string {
  const units: [number, string][] = [
    [1e12, 'TB'],
    [1e9, 'GB'],
    [1e6, 'MB'],
    [1e3, 'KB'],
  ];
  for (const [size, unit] of units) {
    if (count >= size) return `${threeDigits(count / size)} ${unit}`;
  }
  return `${count} B`;
}

function short(value: number): string {
  return value >= 100 ? value.toFixed(0) : value.toFixed(1);
}

function threeDigits(value: number): string {
  return value >= 100 ? value.toFixed(0) : value >= 10 ? value.toFixed(1) : value.toFixed(2);
}

/** A round top for the graph's scale, at least 1 kbps: 1, 2 or 5 × 10ⁿ. */
export function scaleTop(history: Speeds[]): number {
  const most = Math.max(1000, ...history.flatMap((s) => [s.received_bps, s.sent_bps]));
  const power = 10 ** Math.floor(Math.log10(most));
  return [1, 2, 5, 10].map((m) => m * power).find((top) => top >= most)!;
}
