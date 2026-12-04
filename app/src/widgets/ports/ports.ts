// Port Check: checking TCP or UDP ports on a host. Mirrors
// crates/protocol/src/ports.rs.

import type { ServiceClient } from '../../lib/service/client';
import { text } from '../../lib/text';

export type Transport = 'tcp' | 'udp';
export type PortStatus = 'open' | 'closed' | 'filtered';

export const TIMEOUT_MS = 2000;
export const MAX_PORTS = 1024;

export interface PortResult {
  port: number;
  status: PortStatus;
  service: string | null;
  title: string | null;
  time_ms: number | null;
}

export interface PortCheckState {
  running: boolean;
  host: string | null;
  address: string | null;
  protocol: Transport;
  ports: number[];
  results: PortResult[];
}

/** Port groups added in one click. */
export const COMMON: { name: string; ports: number[] }[] = [
  { name: 'Web', ports: [80, 443] },
  { name: 'Remote', ports: [22, 3389] },
  { name: 'Mail', ports: [25, 587] },
];

export const STATE = 'ports.state';
export const CHECK = 'ports.check';
export const STOP = 'ports.stop';
export const CHANGED = 'ports.changed';

export function portsState(client: ServiceClient): Promise<PortCheckState> {
  return client.request<PortCheckState>(STATE);
}

export function checkPorts(
  client: ServiceClient,
  host: string,
  ports: number[],
  protocol: Transport,
): Promise<PortCheckState> {
  return client.request<PortCheckState>(CHECK, { host, ports, protocol });
}

export function stopCheck(client: ServiceClient): Promise<PortCheckState> {
  return client.request<PortCheckState>(STOP);
}

export function onPortsChanged(
  client: ServiceClient,
  listener: (state: PortCheckState) => void,
): () => void {
  return client.onEvent((event, data) => {
    if (event === CHANGED) listener(data as PortCheckState);
  });
}

/** `80, 443` with `ports` added, each once, in the order first typed. */
export function withPorts(typed: string, ports: number[]): string {
  const have = typed
    .split(/[\s,;]+/)
    .map((part) => part.trim())
    .filter(Boolean);
  for (const port of ports) {
    if (!have.includes(String(port))) have.push(String(port));
  }
  return have.join(', ');
}

/** What a result means: `HTTP · "Router login"`, `connection refused`, … */
export function describeResult(result: PortResult, protocol: Transport): string {
  const t = text.ports;
  if (result.status === 'open') {
    const parts = [
      result.service,
      result.title ? `“${result.title}”` : null,
      protocol === 'udp' ? t.answered : null,
    ].filter(Boolean);
    return parts.length ? parts.join(' · ') : t.openPlain;
  }
  const what = result.service ? `${result.service} · ` : '';
  if (result.status === 'closed') return what + (protocol === 'tcp' ? t.refused : t.unreachable);
  return what + (protocol === 'tcp' ? t.noReply : t.noReplyUdp);
}

/** A port this PC listens on. */
export interface ListeningPort {
  protocol: Transport;
  address: string;
  port: number;
  pid: number;
  program: string | null;
  services: string[];
}

export const LISTENING = 'ports.listening';

export async function listening(client: ServiceClient): Promise<ListeningPort[]> {
  return (await client.request<{ ports: ListeningPort[] }>(LISTENING)).ports;
}

/** `svchost · Remote Desktop Services`, `System`, or the PID if the program
 * has ended. */
export function programText(port: ListeningPort): string {
  const program = port.program?.replace(/\.exe$/i, '') ?? `PID ${port.pid}`;
  return port.services.length ? `${program} · ${port.services.join(', ')}` : program;
}

/** Whether a listening port matches what was typed: its number, or part
 * of its program, services or address. */
export function matchesFilter(port: ListeningPort, typed: string): boolean {
  const filter = typed.trim().toLowerCase();
  if (!filter) return true;
  if (/^\d+$/.test(filter)) return String(port.port).startsWith(filter);
  return [programText(port), port.address, String(port.pid)].some((s) =>
    s.toLowerCase().includes(filter),
  );
}
