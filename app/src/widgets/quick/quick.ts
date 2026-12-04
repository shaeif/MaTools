// Quick Actions: one-click network fixes. Mirrors
// crates/protocol/src/quick.rs.

import type { ServiceClient } from '../../lib/service/client';

export type Fix = 'flush_dns' | 'renew_dhcp' | 'clear_arp' | 'reset_network';

export interface FixReply {
  fix: Fix;
  /** For `renew_dhcp`: the adapters renewed, by name. */
  adapters: string[];
  /** The PC must restart for the fix to take effect. */
  restart_needed: boolean;
}

export const FIX = 'quick.fix';

export const FIXES: Fix[] = ['flush_dns', 'renew_dhcp', 'clear_arp', 'reset_network'];

export function runFix(client: ServiceClient, fix: Fix): Promise<FixReply> {
  return client.request<FixReply>(FIX, { fix });
}

/** `16:41`, the local time a result came in. */
export function clock(at: Date): string {
  return `${String(at.getHours()).padStart(2, '0')}:${String(at.getMinutes()).padStart(2, '0')}`;
}
