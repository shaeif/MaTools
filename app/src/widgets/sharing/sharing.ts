// Internet Sharing (Windows' ICS). Mirrors crates/protocol/src/sharing.rs.

import type { ServiceClient } from '../../lib/service/client';
import type { Adapter } from '../ip-config/adapters';

export interface SharingState {
  on: boolean;
  /** The adapter whose internet is shared, while on. */
  from: string | null;
  /** The adapter the devices are on, while on. */
  to: string | null;
  /** The shared-to adapter's address, while on. */
  address: string | null;
  /** Devices heard on the shared-to adapter lately. */
  devices: number;
  /** The DHCP Server waits for sharing to end. */
  dhcp_paused: boolean;
}

export const SHARED_ADDRESS = '192.168.137.1';
export const STATE = 'sharing.state';
export const START = 'sharing.start';
export const STOP = 'sharing.stop';
export const CHANGED = 'sharing.changed';
/** How often the number of devices is read again while the widget is open. */
export const REFRESH_MS = 10_000;

export function sharingState(client: ServiceClient): Promise<SharingState> {
  return client.request<SharingState>(STATE);
}

export function startSharing(
  client: ServiceClient,
  from: string,
  to: string,
): Promise<SharingState> {
  return client.request<SharingState>(START, { from, to });
}

export function stopSharing(client: ServiceClient): Promise<SharingState> {
  return client.request<SharingState>(STOP);
}

export function onChanged(
  client: ServiceClient,
  listener: (state: SharingState) => void,
): () => void {
  return client.onEvent((event, data) => {
    if (event === CHANGED) listener(data as SharingState);
  });
}

/** The adapters to share from and to at first: the one with internet, and another one. */
export function firstPair(adapters: Adapter[]): { from?: string; to?: string } {
  const from = adapters.find((a) => a.connected && a.gateway) ?? adapters.find((a) => a.connected);
  const others = adapters.filter((a) => a.id !== from?.id);
  const to = others.find((a) => a.connected && !a.gateway) ?? others[0];
  return { from: from?.id, to: to?.id };
}
