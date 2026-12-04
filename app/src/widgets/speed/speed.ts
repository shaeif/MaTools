// Speed Test: iperf3 tests to a server. Mirrors crates/protocol/src/speed.rs.

import type { ServiceClient } from '../../lib/service/client';

export type Protocol = 'tcp' | 'udp';
export type TestStatus = 'connecting' | 'running' | 'done' | 'failed' | 'stopped';

export interface TestRequest {
  server: string;
  port: number;
  protocol: Protocol;
  seconds: number;
  streams: number;
  reverse: boolean;
}

export interface Test {
  request: TestRequest;
  status: TestStatus;
  /** Bits per second, one per second so far. */
  per_second: number[];
  average_bps: number | null;
  sent_bytes: number | null;
  retransmits: number | null;
  lost_percent: number | null;
  jitter_ms: number | null;
  error: string | null;
}

/** A test another PC ran against this PC's iperf3 server. */
export interface ServerTest {
  from: string;
  /** When it began, in milliseconds since 1970. */
  at_ms: number;
  protocol: Protocol;
  seconds: number;
  /** This PC sent (the other PC used `-R`). */
  reverse: boolean;
  bits_per_second: number;
}

export interface ServerState {
  running: boolean;
  port: number;
  /** Newest first. */
  tests: ServerTest[];
  /** Why the server stopped by itself. */
  error: string | null;
}

export interface SpeedState {
  test: Test | null;
  server: ServerState;
}

export const DEFAULT_PORT = 5201;
export const STATE = 'speed.state';
export const RUN = 'speed.run';
export const STOP = 'speed.stop';
export const CHANGED = 'speed.changed';
export const SERVER_START = 'speed.server_start';
export const SERVER_STOP = 'speed.server_stop';

export function speedState(client: ServiceClient): Promise<SpeedState> {
  return client.request<SpeedState>(STATE);
}

export function runTest(client: ServiceClient, request: TestRequest): Promise<SpeedState> {
  return client.request<SpeedState>(RUN, request);
}

export function stopTest(client: ServiceClient): Promise<SpeedState> {
  return client.request<SpeedState>(STOP);
}

export function startServer(client: ServiceClient, port: number): Promise<SpeedState> {
  return client.request<SpeedState>(SERVER_START, { port });
}

export function stopServer(client: ServiceClient): Promise<SpeedState> {
  return client.request<SpeedState>(SERVER_STOP);
}

export function onChanged(
  client: ServiceClient,
  listener: (state: SpeedState) => void,
): () => void {
  return client.onEvent((event, data) => {
    if (event === CHANGED) listener(data as SpeedState);
  });
}

export function isRunning(test: Test | null | undefined): boolean {
  return test?.status === 'connecting' || test?.status === 'running';
}

/** `941` `Mbit/s`, `2.31` `Gbit/s`, `640` `kbit/s`. */
export function speed(bps: number): { value: string; unit: string } {
  if (bps >= 1e9) return { value: (bps / 1e9).toFixed(2), unit: 'Gbit/s' };
  if (bps >= 1e6) return { value: digits(bps / 1e6), unit: 'Mbit/s' };
  return { value: digits(bps / 1e3), unit: 'kbit/s' };
}

function digits(value: number): string {
  if (value >= 100) return value.toFixed(0);
  if (value >= 10) return value.toFixed(1);
  return value.toFixed(2);
}

export function speedText(bps: number): string {
  const s = speed(bps);
  return `${s.value} ${s.unit}`;
}
