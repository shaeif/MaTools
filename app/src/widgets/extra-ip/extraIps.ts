// Extra IPs: more fixed addresses on an adapter next to its main one.
// Mirrors the extra address requests in crates/protocol/src/ip_config.rs.

import type { ServiceClient } from '../../lib/service/client';
import type { Adapter, AdaptersReply } from '../ip-config/adapters';

export const ADD_ADDRESS = 'ip_config.add_address';
export const REMOVE_ADDRESS = 'ip_config.remove_address';
export const REMOVE_EXTRA = 'ip_config.remove_extra_addresses';

/** Adds an extra address; resolves with every adapter afterwards. */
export async function addAddress(
  client: ServiceClient,
  adapterId: string,
  address: string,
  prefix: number,
): Promise<Adapter[]> {
  return (
    await client.request<AdaptersReply>(ADD_ADDRESS, { adapter_id: adapterId, address, prefix })
  ).adapters;
}

/** Removes an extra address; resolves with every adapter afterwards. */
export async function removeAddress(
  client: ServiceClient,
  adapterId: string,
  address: string,
): Promise<Adapter[]> {
  return (await client.request<AdaptersReply>(REMOVE_ADDRESS, { adapter_id: adapterId, address }))
    .adapters;
}

/** Removes every extra address, keeping the main one. */
export async function removeExtra(client: ServiceClient, adapterId: string): Promise<Adapter[]> {
  return (await client.request<AdaptersReply>(REMOVE_EXTRA, { adapter_id: adapterId })).adapters;
}

/** The adapter to start on: the first with a fixed address, else the first. */
export function firstChoice(adapters: Adapter[]): Adapter | undefined {
  return adapters.find((a) => !a.dhcp) ?? adapters[0];
}
