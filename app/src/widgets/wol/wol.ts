// Wake-on-LAN: saved devices and waking them. Mirrors
// crates/protocol/src/wol.rs.

import type { ServiceClient } from '../../lib/service/client';
import type { Adapter } from '../ip-config/adapters';

export const PORTS = [9, 7];
export const DEFAULT_PORT = 9;
export const EVERYWHERE = '255.255.255.255';

export interface WolDevice {
  id: number;
  name: string;
  /** `AA-BB-CC-DD-EE-FF`. */
  mac: string;
  address: string;
  port: number;
  /** Milliseconds since 1970. */
  last_woken_at: number | null;
}

export interface WolState {
  devices: WolDevice[];
}

export interface DeviceDraft {
  name: string;
  mac: string;
  address: string;
  port: number;
}

export const STATE = 'wol.state';
export const SAVE = 'wol.save';
export const REMOVE = 'wol.remove';
export const WAKE = 'wol.wake';
export const CHANGED = 'wol.changed';

export function wolState(client: ServiceClient): Promise<WolState> {
  return client.request<WolState>(STATE);
}

export function saveDevice(client: ServiceClient, device: DeviceDraft): Promise<WolState> {
  return client.request<WolState>(SAVE, device);
}

export function removeDevice(client: ServiceClient, id: number): Promise<WolState> {
  return client.request<WolState>(REMOVE, { id });
}

export function wake(
  client: ServiceClient,
  target: { mac: string; address: string; port: number },
): Promise<WolState> {
  return client.request<WolState>(WAKE, {
    mac: target.mac,
    address: target.address,
    port: target.port,
  });
}

export function onWolChanged(
  client: ServiceClient,
  listener: (state: WolState) => void,
): () => void {
  return client.onEvent((event, data) => {
    if (event === CHANGED) listener(data as WolState);
  });
}

/** The broadcast address of a network: `192.168.50.7/24` → `192.168.50.255`. */
export function broadcastOf(address: string, prefix: number): string {
  const value = address.split('.').reduce((n, part) => n * 256 + Number(part), 0);
  const host = prefix >= 32 ? 0 : 0xffffffff >>> prefix;
  const broadcast = (value | host) >>> 0;
  return [24, 16, 8, 0].map((shift) => (broadcast >>> shift) & 255).join('.');
}

/** Where a new device's packets go: the broadcast address of the first
 * connected network (one with a gateway first), else everywhere. */
export function defaultSendTo(adapters: Adapter[]): string {
  const connected = adapters.filter((a) => a.connected);
  const ordered = [...connected.filter((a) => a.gateway), ...connected.filter((a) => !a.gateway)];
  for (const adapter of ordered) {
    const found = adapter.addresses.find((i) => !i.address.startsWith('169.254.'));
    if (found) return broadcastOf(found.address, found.prefix);
  }
  return EVERYWHERE;
}
