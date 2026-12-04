// Hosts File: the entries of the hosts file and saving changes to them.
// Mirrors crates/protocol/src/hosts.rs.

import type { ServiceClient } from '../../lib/service/client';

export interface HostsEntry {
  /** The line it is on, or `null` for one being added. */
  line: number | null;
  enabled: boolean;
  address: string;
  names: string[];
  comment: string | null;
}

export interface HostsState {
  version: string;
  entries: HostsEntry[];
}

export interface SaveReply {
  state: HostsState;
  backup: string;
  /** `null` when not asked to flush DNS. */
  dns_flushed: boolean | null;
}

export const STATE = 'hosts.state';
export const SAVE = 'hosts.save';

export function hostsState(client: ServiceClient): Promise<HostsState> {
  return client.request<HostsState>(STATE);
}

export function saveHosts(
  client: ServiceClient,
  version: string,
  entries: HostsEntry[],
  flushDns: boolean,
): Promise<SaveReply> {
  return client.request<SaveReply>(SAVE, { version, entries, flush_dns: flushDns });
}

const IPV4 = /^(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)(\.(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)){3}$/;

/** An IPv4 address, or something shaped like an IPv6 one (the service checks it fully). */
export function isAddress(text: string): boolean {
  return IPV4.test(text) || (/^[0-9a-f:.]+$/i.test(text) && (text.match(/:/g) ?? []).length >= 2);
}

/** Letters, digits, `-` and `_`, in dot-separated labels (as the service checks). */
export function isHostName(text: string): boolean {
  return (
    text.length > 0 &&
    text.length <= 253 &&
    text.split('.').every((label) => /^[A-Za-z0-9_-]{1,63}$/.test(label))
  );
}

/** Whether two lists of entries would save the same file. */
export function sameEntries(a: HostsEntry[], b: HostsEntry[]): boolean {
  return (
    a.length === b.length &&
    a.every(
      (e, i) =>
        e.line === b[i].line &&
        e.enabled === b[i].enabled &&
        e.address === b[i].address &&
        e.names.join(' ') === b[i].names.join(' ') &&
        e.comment === b[i].comment,
    )
  );
}

/** Whether the entry's address, names or comment contain `query`. */
export function matches(entry: HostsEntry, query: string): boolean {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  return [entry.address, ...entry.names, entry.comment ?? ''].some((t) =>
    t.toLowerCase().includes(q),
  );
}
