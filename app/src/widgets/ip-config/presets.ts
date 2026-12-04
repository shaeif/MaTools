// Presets: saved, named address settings, kept by the MaTools Service and
// shared by every user of the PC. Mirrors `Preset` in
// crates/protocol/src/ip_config.rs.

import type { ServiceClient } from '../../lib/service/client';
import type { AddressSettings, Ipv4Settings } from './adapters';

export interface Preset {
  id: string;
  name: string;
  address: AddressSettings;
  /** `null` is automatic DNS (DHCP only). */
  dns: string[] | null;
}

interface PresetsReply {
  presets: Preset[];
}

export const PRESETS = 'ip_config.presets';
export const SAVE_PRESET = 'ip_config.save_preset';
export const RENAME_PRESET = 'ip_config.rename_preset';
export const DELETE_PRESET = 'ip_config.delete_preset';
export const PRESETS_CHANGED = 'ip_config.presets_changed';

export async function presets(client: ServiceClient): Promise<Preset[]> {
  return (await client.request<PresetsReply>(PRESETS)).presets;
}

/** Saves settings as a new Preset; resolves with every Preset. */
export async function savePreset(
  client: ServiceClient,
  name: string,
  settings: Ipv4Settings,
): Promise<Preset[]> {
  return (await client.request<PresetsReply>(SAVE_PRESET, { name, ...settings })).presets;
}

export async function renamePreset(
  client: ServiceClient,
  id: string,
  name: string,
): Promise<Preset[]> {
  return (await client.request<PresetsReply>(RENAME_PRESET, { id, name })).presets;
}

export async function deletePreset(client: ServiceClient, id: string): Promise<Preset[]> {
  return (await client.request<PresetsReply>(DELETE_PRESET, { id })).presets;
}

/** Calls `listener` with every Preset whenever one is saved, renamed or deleted. */
export function onPresetsChanged(
  client: ServiceClient,
  listener: (presets: Preset[]) => void,
): () => void {
  return client.onEvent((event, data) => {
    if (event === PRESETS_CHANGED) listener((data as PresetsReply).presets);
  });
}
