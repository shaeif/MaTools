// Allow ping: whether this PC answers pings, and on which Network profiles.
// Mirrors crates/protocol/src/firewall.rs.

import type { ServiceClient } from '../../lib/service/client';

export interface NetworkProfiles {
  domain: boolean;
  private: boolean;
  public: boolean;
}

export interface PingSettings {
  allowed: boolean;
  profiles: NetworkProfiles;
  ipv6: boolean;
}

export const PING = 'firewall.ping';
export const SET_PING = 'firewall.set_ping';
export const PING_CHANGED = 'firewall.ping_changed';

export function pingSettings(client: ServiceClient): Promise<PingSettings> {
  return client.request<PingSettings>(PING);
}

export function setPing(client: ServiceClient, settings: PingSettings): Promise<PingSettings> {
  return client.request<PingSettings>(SET_PING, settings);
}

export function onPingChanged(
  client: ServiceClient,
  listener: (settings: PingSettings) => void,
): () => void {
  return client.onEvent((event, data) => {
    if (event === PING_CHANGED) listener(data as PingSettings);
  });
}
