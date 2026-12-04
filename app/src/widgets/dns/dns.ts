// DNS Lookup: one name, one record type, several servers at once. Mirrors
// crates/protocol/src/dns.rs.

import type { ServiceClient } from '../../lib/service/client';
import { text } from '../../lib/text';

export type RecordType = 'A' | 'AAAA' | 'MX' | 'TXT' | 'CNAME' | 'NS' | 'PTR' | 'SOA';

export const RECORD_TYPES: RecordType[] = ['A', 'AAAA', 'MX', 'TXT', 'CNAME', 'NS', 'PTR', 'SOA'];

export type LookupStatus =
  'answer' | 'no_records' | 'no_such_name' | 'server_failure' | 'refused' | 'no_answer' | 'failed';

export interface DnsRecord {
  record_type: string;
  value: string;
  ttl: number;
}

export interface ServerAnswer {
  server: string | null;
  system: boolean;
  status: LookupStatus;
  records: DnsRecord[];
  time_ms: number | null;
  detail: string | null;
}

export interface LookupReply {
  query: string;
  record_type: RecordType;
  answers: ServerAnswer[];
}

export const LOOKUP = 'dns.lookup';
export const MAX_SERVERS = 8;

/** Public resolvers offered by name. */
export const KNOWN: Record<string, string> = {
  '1.1.1.1': 'Cloudflare',
  '1.0.0.1': 'Cloudflare',
  '8.8.8.8': 'Google',
  '8.8.4.4': 'Google',
  '9.9.9.9': 'Quad9',
};

export const DEFAULT_SERVERS = ['1.1.1.1', '8.8.8.8'];

export function lookup(
  client: ServiceClient,
  request: { name: string; record_type: RecordType; system: boolean; servers: string[] },
): Promise<LookupReply> {
  return client.request<LookupReply>(LOOKUP, request);
}

/** `System · 192.168.50.1`, `Cloudflare · 1.1.1.1`, or the address. */
export function serverLabel(answer: ServerAnswer): string {
  const t = text.dns;
  if (answer.system) return answer.server ? `${t.system} · ${answer.server}` : t.system;
  const name = answer.server ? KNOWN[answer.server] : undefined;
  return name ? `${name} · ${answer.server}` : (answer.server ?? '');
}

/** What the server said: its records, one per line, or why there are none. */
export function answerLines(answer: ServerAnswer, asked: RecordType): string[] {
  const t = text.dns.status;
  if (answer.status === 'answer') {
    // Records on the way (a CNAME) in the order given, then the ones
    // asked for sorted, since servers rotate them: MX by preference.
    const chain = answer.records.filter((r) => r.record_type !== asked);
    const wanted = answer.records
      .filter((r) => r.record_type === asked)
      .map((r) => r.value)
      .sort(asked === 'MX' ? byPreference : (a, b) => a.localeCompare(b));
    return [...chain.map((r) => `${r.record_type} ${r.value}`), ...wanted];
  }
  if (answer.status === 'failed') return [t.failed(answer.detail ?? '')];
  return [t[answer.status]];
}

function byPreference(a: string, b: string): number {
  return parseInt(a, 10) - parseInt(b, 10) || a.localeCompare(b);
}

/** Statuses that are an answer from the server, to compare. */
const ANSWERED: LookupStatus[] = ['answer', 'no_records', 'no_such_name'];

function signature(answer: ServerAnswer): string {
  return `${answer.status}|${answer.records
    .map((r) => `${r.record_type} ${r.value}`)
    .sort()
    .join(',')}`;
}

/**
 * Which answers differ from the first server that answered; servers that
 * gave no answer are not compared.
 */
export function differences(answers: ServerAnswer[]): boolean[] {
  const first = answers.find((a) => ANSWERED.includes(a.status));
  if (!first) return answers.map(() => false);
  const expected = signature(first);
  return answers.map((a) => ANSWERED.includes(a.status) && signature(a) !== expected);
}

/**
 * The PC's own DNS server knows the name but every other server that
 * answered says it doesn't exist: an internal name.
 */
export function onlyLocal(answers: ServerAnswer[]): boolean {
  const system = answers.find((a) => a.system);
  const others = answers.filter((a) => !a.system && ANSWERED.includes(a.status));
  return (
    system?.status === 'answer' &&
    others.length > 0 &&
    others.every((a) => a.status === 'no_such_name')
  );
}

/** `3 ms`, `0.4 ms`. */
export function timeText(ms: number | null): string {
  if (ms === null) return '';
  return ms < 10 ? `${Math.round(ms * 10) / 10} ms` : `${Math.round(ms)} ms`;
}

/** The results as plain text, for the clipboard. */
export function resultsText(reply: LookupReply): string {
  const lines = [`${reply.record_type} ${reply.query}`];
  for (const answer of reply.answers) {
    const time = timeText(answer.time_ms);
    lines.push(`${serverLabel(answer)}${time ? `  ${time}` : ''}`);
    for (const line of answerLines(answer, reply.record_type)) lines.push(`  ${line}`);
  }
  return lines.join('\n');
}
