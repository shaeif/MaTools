// Traceroute: the latest trace and its hops. Mirrors TraceState in
// crates/protocol/src/ping.rs.

import type { ServiceClient } from '../../lib/service/client';
import { formatMs } from './ping';

export const MAX_HOPS_CHOICES = [30, 15, 64];

export interface Hop {
  ttl: number;
  /** `null` for a hop that didn't reply. */
  address: string | null;
  name: string | null;
  time_ms: number | null;
}

export interface TraceState {
  running: boolean;
  target: string | null;
  address: string | null;
  max_hops: number;
  hops: Hop[];
  reached: boolean;
}

export const TRACE_STATE = 'trace.state';
export const TRACE_START = 'trace.start';
export const TRACE_STOP = 'trace.stop';
export const TRACE_CHANGED = 'trace.changed';

export function traceState(client: ServiceClient): Promise<TraceState> {
  return client.request<TraceState>(TRACE_STATE);
}

export function startTrace(
  client: ServiceClient,
  target: string,
  maxHops: number,
): Promise<TraceState> {
  return client.request<TraceState>(TRACE_START, { target, max_hops: maxHops });
}

export function stopTrace(client: ServiceClient): Promise<TraceState> {
  return client.request<TraceState>(TRACE_STOP);
}

export function onTraceChanged(
  client: ServiceClient,
  listener: (state: TraceState) => void,
): () => void {
  return client.onEvent((event, data) => {
    if (event === TRACE_CHANGED) listener(data as TraceState);
  });
}

/** The trace as text to paste: one line per hop. */
export function traceText(state: TraceState): string {
  const title = `Traceroute to ${state.target ?? ''}${
    state.address && state.address !== state.target ? ` (${state.address})` : ''
  }`;
  const hops = state.hops.map((hop) =>
    hop.address
      ? `${hop.ttl}  ${hop.address}${hop.name ? ` ${hop.name}` : ''}  ${formatMs(hop.time_ms)}`
      : `${hop.ttl}  *  no reply`,
  );
  return [title, ...hops].join('\n');
}
