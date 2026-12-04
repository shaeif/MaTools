// Ping: the targets pinged continuously and how they answer. Mirrors
// crates/protocol/src/ping.rs.

import type { ServiceClient } from '../../lib/service/client';

export const INTERVALS = [1000, 500, 5000];

export interface PingTarget {
  id: number;
  /** As typed: an address or a host name. */
  target: string;
  address: string;
  sent: number;
  received: number;
  last_ms: number | null;
  average_ms: number | null;
  /** Latest pings, oldest first: a reply's time or `null` for no answer. */
  history: (number | null)[];
  started_at: number;
}

export interface PingState {
  running: boolean;
  interval_ms: number;
  /** In the order added. */
  targets: PingTarget[];
}

export const STATE = 'ping.state';
export const ADD = 'ping.add';
export const REMOVE = 'ping.remove';
export const SET_INTERVAL = 'ping.set_interval';
export const SET_RUNNING = 'ping.set_running';
export const CHANGED = 'ping.changed';
export const RESULT = 'ping.result';

export function pingState(client: ServiceClient): Promise<PingState> {
  return client.request<PingState>(STATE);
}

export function addTarget(client: ServiceClient, target: string): Promise<PingState> {
  return client.request<PingState>(ADD, { target });
}

/** Pings `address` in the Ping tool, unless it is pinged already. */
export async function pingAddress(client: ServiceClient, address: string): Promise<void> {
  const state = await pingState(client);
  if (!state.targets.some((t) => t.address === address || t.target === address)) {
    await addTarget(client, address);
  }
}

export function removeTarget(client: ServiceClient, id: number): Promise<PingState> {
  return client.request<PingState>(REMOVE, { id });
}

export function setInterval(client: ServiceClient, intervalMs: number): Promise<PingState> {
  return client.request<PingState>(SET_INTERVAL, { interval_ms: intervalMs });
}

export function setRunning(client: ServiceClient, running: boolean): Promise<PingState> {
  return client.request<PingState>(SET_RUNNING, { running });
}

/** Lost pings as a whole percentage; `null` before the first ping. */
export function lossPercent(target: PingTarget): number | null {
  if (target.sent === 0) return null;
  return Math.round((100 * (target.sent - target.received)) / target.sent);
}

/** Answering badly: the last ping got no answer, or a fifth or more were lost. */
export function failing(target: PingTarget): boolean {
  const loss = lossPercent(target);
  return target.sent > 0 && (target.last_ms === null || (loss ?? 0) >= 20);
}

/** `<1 ms`, `2.3 ms`, `14 ms`; a dash for none. */
export function formatMs(ms: number | null): string {
  if (ms === null) return '–';
  if (ms < 1) return '<1 ms';
  return ms < 10 ? `${Number(ms.toFixed(1))} ms` : `${Math.round(ms)} ms`;
}

/** `1 s`, `500 ms`, `5 s`. */
export function formatInterval(ms: number): string {
  return ms % 1000 === 0 ? `${ms / 1000} s` : `${ms} ms`;
}

/** `just now`, `6 min ago`, `2 h ago`, measured from `now`. */
export function ago(at: number, now: number): string {
  const minutes = Math.floor((now - at) / 60_000);
  if (minutes < 1) return 'just now';
  if (minutes < 60) return `${minutes} min ago`;
  return `${Math.floor(minutes / 60)} h ago`;
}

/** The results as text to paste: one line per target. */
export function resultsText(state: PingState): string {
  return state.targets
    .map((t) => {
      const loss = lossPercent(t);
      const name = t.target === t.address ? t.address : `${t.target} (${t.address})`;
      return `${name}: average ${formatMs(t.average_ms)}, loss ${loss === null ? '–' : `${loss}%`}, ${t.sent} sent`;
    })
    .join('\n');
}
