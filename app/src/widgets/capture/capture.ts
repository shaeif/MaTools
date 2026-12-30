// Packet Capture: recording what passes an interface, and studying it or a
// capture file. Mirrors crates/protocol/src/capture.rs.

import { csv } from '../../lib/csv';
import type { ServiceClient } from '../../lib/service/client';

export interface CaptureSettings {
  interface_id: string | null;
  /** In tcpdump's filter language; empty for everything. */
  filter: string;
  /** Also packets for other devices that reach the interface. */
  promiscuous: boolean;
  /** Bytes kept of each packet; `null` keeps all of it. */
  snapshot: number | null;
  stop_packets: number | null;
  stop_seconds: number | null;
  stop_megabytes: number | null;
  save: boolean;
  /** A full Windows path, e.g. `C:\Logs\Captures`. */
  folder: string;
}

export interface Interface {
  id: string;
  /** `null` for what Windows doesn't list as an adapter. */
  name: string | null;
  description: string;
  address: string | null;
  connected: boolean;
  /** Traffic between programs on this PC. */
  loopback: boolean;
}

export type Ended =
  'stopped' | 'packet_limit' | 'time_limit' | 'size_limit' | 'interface_gone' | 'save_failed';

export interface CaptureFile {
  folder: string;
  name: string;
  size: number;
}

export interface CaptureState {
  npcap: boolean;
  running: boolean;
  settings: CaptureSettings;
  /** Packet ids start over with each; 0: nothing captured yet. */
  run: number;
  started_ms: number | null;
  ended_ms: number | null;
  ended: Ended | null;
  packets: number;
  bytes: number;
  /** Missed because the PC could not keep up. */
  dropped: number;
  file: CaptureFile | null;
  /** The file being shown, if the packets came from one. */
  opened: string | null;
  /** How many packets are still held to show. */
  kept: number;
  /** The file had more packets than can be held. */
  partial: boolean;
}

/** A TCP or UDP conversation, as in `tcp.stream` and `udp.stream`. */
export interface Stream {
  tcp: boolean;
  number: number;
}

export type Note =
  | 'retransmission'
  | 'out_of_order'
  | 'missing_before'
  | 'duplicate_ack'
  | 'zero_window'
  | 'keep_alive'
  | 'reset';

export interface Packet {
  id: number;
  /** Microseconds since 1970. */
  time_us: number;
  source: string;
  destination: string;
  protocol: string;
  length: number;
  info: string;
  stream: Stream | null;
  note: Note | null;
}

export interface PacketsRequest {
  after: number;
  before?: number;
  filter: string;
}

export interface PacketsReply {
  run: number;
  packets: Packet[];
  /** How many there are, with those that didn't fit. */
  matching: number;
}

export interface Layer {
  name: string;
  summary: string;
  start: number;
  length: number;
  fields: [string, string][];
}

export interface PacketDetails {
  id: number;
  layers: Layer[];
  /** In hexadecimal. */
  data: string;
}

export interface Followed {
  a: string;
  b: string;
  parts: { from_a: boolean; data: string }[];
  more: boolean;
}

export interface Conversation {
  a: string;
  b: string;
  protocol: string;
  stream: Stream | null;
  packets_a_to_b: number;
  bytes_a_to_b: number;
  packets_b_to_a: number;
  bytes_b_to_a: number;
  duration_us: number;
}

export interface Endpoint {
  address: string;
  packets_sent: number;
  bytes_sent: number;
  packets_received: number;
  bytes_received: number;
}

export interface Statistics {
  packets: number;
  bytes: number;
  duration_us: number;
  protocols: { name: string; depth: number; packets: number; bytes: number }[];
  conversations: Conversation[];
  endpoints: Endpoint[];
  step_seconds: number;
  over_time: { at: number; packets: number; bytes: number }[];
  notes: { note: Note; packets: number }[];
}

export const CHANGED = 'capture.changed';

export const captureState = (client: ServiceClient) =>
  client.request<CaptureState>('capture.state');

export const interfaces = async (client: ServiceClient) =>
  (await client.request<{ interfaces: Interface[] }>('capture.interfaces')).interfaces;

export const startCapture = (client: ServiceClient, settings: CaptureSettings) =>
  client.request<CaptureState>('capture.start', settings);

export const stopCapture = (client: ServiceClient) => client.request<CaptureState>('capture.stop');

export const clearCapture = (client: ServiceClient) =>
  client.request<CaptureState>('capture.clear');

export const openCapture = (client: ServiceClient, path: string) =>
  client.request<CaptureState>('capture.open', { path });

export const saveCapture = (client: ServiceClient, filter: string, folder: string) =>
  client.request<{ file: CaptureFile; packets: number }>('capture.save', {
    filter,
    folder,
  });

export const packets = (client: ServiceClient, request: PacketsRequest) =>
  client.request<PacketsReply>('capture.packets', request);

export const packetDetails = (client: ServiceClient, id: number) =>
  client.request<PacketDetails>('capture.packet', { id });

export const followStream = (client: ServiceClient, stream: Stream) =>
  client.request<Followed>('capture.follow', { stream });

export const statistics = (client: ServiceClient, filter: string) =>
  client.request<Statistics>('capture.statistics', { filter });

export function onCaptureChanged(
  client: ServiceClient,
  listener: (state: CaptureState) => void,
): () => void {
  return client.onEvent((event, data) => {
    if (event === CHANGED) listener(data as CaptureState);
  });
}

/** Whether settings kept by an earlier MaTools can be used. */
export function isSettings(value: unknown): value is CaptureSettings {
  if (typeof value !== 'object' || value === null) return false;
  const s = value as Record<string, unknown>;
  const count = (n: unknown) => n === null || (typeof n === 'number' && Number.isInteger(n));
  return (
    (s.interface_id === null || typeof s.interface_id === 'string') &&
    typeof s.filter === 'string' &&
    typeof s.promiscuous === 'boolean' &&
    count(s.snapshot) &&
    count(s.stop_packets) &&
    count(s.stop_seconds) &&
    count(s.stop_megabytes) &&
    typeof s.save === 'boolean' &&
    typeof s.folder === 'string'
  );
}

/** Ready-made capture filters, in tcpdump's language. */
export const CAPTURE_FILTERS = [
  { id: 'ping', filter: 'icmp or icmp6' },
  { id: 'arp', filter: 'arp' },
  { id: 'dns', filter: 'port 53' },
  { id: 'dhcp', filter: 'port 67 or port 68' },
  { id: 'web', filter: 'tcp port 80 or port 443' },
  {
    id: 'neighbors',
    filter: 'ether proto 0x88cc or ether host 01:00:0c:cc:cc:cc',
  },
  { id: 'voice', filter: 'port 5060 or udp portrange 10000-20000' },
  { id: 'syslog', filter: 'udp port 514 or udp port 161 or udp port 162' },
  { id: 'broadcast', filter: 'broadcast or multicast' },
  { id: 'opening', filter: 'tcp[tcpflags] & (tcp-syn|tcp-rst) != 0' },
] as const;

/** Ready-made display filters, in Wireshark's language. */
export const DISPLAY_FILTERS = [
  { id: 'problems', filter: 'tcp.analysis.flags' },
  { id: 'retransmissions', filter: 'tcp.analysis.retransmission' },
  { id: 'resets', filter: 'tcp.flags.reset == 1' },
  { id: 'opening', filter: 'tcp.flags.syn == 1' },
  { id: 'dns', filter: 'dns' },
  { id: 'dhcp', filter: 'dhcp' },
  { id: 'arp', filter: 'arp' },
  { id: 'web', filter: 'http || tls || quic' },
  { id: 'ping', filter: 'icmp || icmpv6' },
  { id: 'neighbors', filter: 'lldp || cdp || stp' },
] as const;

/** The display filter for one conversation. */
export function streamFilter(stream: Stream): string {
  return `${stream.tcp ? 'tcp' : 'udp'}.stream == ${stream.number}`;
}

/** The display filter for what an address (IP, or MAC) says and hears. */
export function addressFilter(address: string): string {
  const mac = /^([0-9a-f]{2}:){5}[0-9a-f]{2}$/i.test(address);
  if (mac) return `eth.addr == ${address}`;
  return `${address.includes(':') ? 'ipv6' : 'ip'}.addr == ${address}`;
}

/** The tcpdump command that captures the same. */
export function tcpdumpCommand(settings: CaptureSettings, interfaceName: string): string {
  const quoted = (text: string) => (/^[\w.:/\\-]+$/.test(text) ? text : `"${text}"`);
  const words = ['tcpdump', '-i', quoted(interfaceName)];
  if (!settings.promiscuous) words.push('-p');
  if (settings.snapshot !== null) words.push('-s', String(settings.snapshot));
  if (settings.stop_packets !== null) words.push('-c', String(settings.stop_packets));
  if (settings.save) words.push('-w', 'capture.pcap');
  if (settings.filter.trim()) words.push(`"${settings.filter.trim()}"`);
  return words.join(' ');
}

/** `512 B`, `1.4 KB`, `23 MB`. */
export function formatBytes(bytes: number): string {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${unit === 0 || value >= 100 ? Math.round(value) : value.toFixed(1)} ${units[unit]}`;
}

/** `16:42:07.123456`, in this PC's time zone. */
export function clockTime(time_us: number): string {
  const at = new Date(Math.floor(time_us / 1000));
  const two = (n: number) => String(n).padStart(2, '0');
  const micros = String(time_us % 1_000_000).padStart(6, '0');
  return `${two(at.getHours())}:${two(at.getMinutes())}:${two(at.getSeconds())}.${micros}`;
}

/** Seconds since the start, `12.003456`. */
export function sinceStart(time_us: number, start_us: number): string {
  return ((time_us - start_us) / 1_000_000).toFixed(6);
}

/** `0.4 s`, `12 s`, `3 min 5 s`, `2 h 10 min`. */
export function formatDuration(microseconds: number): string {
  const seconds = microseconds / 1_000_000;
  if (seconds < 10) return `${Number(seconds.toFixed(1))} s`;
  const whole = Math.round(seconds);
  if (whole < 60) return `${whole} s`;
  if (whole < 3600) return `${Math.floor(whole / 60)} min ${whole % 60} s`;
  return `${Math.floor(whole / 3600)} h ${Math.floor((whole % 3600) / 60)} min`;
}

/** The colour group a packet is shown in. */
export type Tone = 'bad' | 'warn' | 'name' | 'web' | 'neighbor' | 'ping' | 'udp' | 'plain';

export function tone(packet: Packet): Tone {
  switch (packet.note) {
    case 'retransmission':
    case 'missing_before':
    case 'zero_window':
    case 'reset':
      return 'bad';
    case 'out_of_order':
    case 'duplicate_ack':
      return 'warn';
  }
  switch (packet.protocol) {
    case 'DNS':
    case 'mDNS':
    case 'LLMNR':
    case 'DHCP':
    case 'DHCPv6':
      return 'name';
    case 'HTTP':
    case 'TLS':
    case 'QUIC':
      return 'web';
    case 'ARP':
    case 'LLDP':
    case 'CDP':
    case 'STP':
    case 'EAPOL':
      return 'neighbor';
    case 'ICMP':
    case 'ICMPv6':
      return 'ping';
    case 'UDP':
      return 'udp';
    default:
      return 'plain';
  }
}

export function bytesOf(hex: string): number[] {
  const bytes: number[] = [];
  for (let at = 0; at + 1 < hex.length; at += 2) bytes.push(parseInt(hex.slice(at, at + 2), 16));
  return bytes;
}

const visible = (byte: number) => (byte >= 32 && byte < 127 ? String.fromCharCode(byte) : '.');

export interface HexRow {
  offset: string;
  /** Before, in and after the bytes picked out. */
  hex: [string, string, string];
  text: [string, string, string];
}

/** Bytes in rows of 16, with those from `start` to `end` picked out. */
export function hexRows(bytes: number[], start = 0, end = 0): HexRow[] {
  const rows: HexRow[] = [];
  for (let at = 0; at < bytes.length; at += 16) {
    const row = bytes.slice(at, at + 16);
    const from = Math.min(Math.max(start - at, 0), row.length);
    const to = Math.min(Math.max(end - at, from), row.length);
    const parts = [row.slice(0, from), row.slice(from, to), row.slice(to)];
    rows.push({
      offset: at.toString(16).padStart(4, '0'),
      hex: parts.map((part) =>
        part.map((b) => `${b.toString(16).padStart(2, '0')} `).join(''),
      ) as HexRow['hex'],
      text: parts.map((part) => part.map(visible).join('')) as HexRow['text'],
    });
  }
  return rows;
}

/** Bytes as text: UTF-8 with its line breaks, everything else as dots. */
export function readable(bytes: number[]): string {
  return new TextDecoder()
    .decode(new Uint8Array(bytes))
    .replace(/\r\n/g, '\n')
    .replace(/[^\P{C}\n\t]|\uFFFD/gu, '.');
}

const CSV_COLUMNS = ['No.', 'Time', 'Source', 'Destination', 'Protocol', 'Length', 'Info', 'Note'];

/** The packets as CSV for Excel. */
export function toCsv(list: Packet[], noteName: (note: Note) => string): string {
  return csv([
    CSV_COLUMNS,
    ...list.map((p) => [
      String(p.id),
      clockTime(p.time_us),
      p.source,
      p.destination,
      p.protocol,
      String(p.length),
      p.info,
      p.note ? noteName(p.note) : '',
    ]),
  ]);
}

/** Every packet the filter lets through, a page at a time. */
export async function allPackets(client: ServiceClient, filter: string): Promise<Packet[]> {
  const pages: Packet[][] = [];
  let before: number | undefined;
  for (;;) {
    const page = await packets(client, { after: 0, before, filter });
    if (page.packets.length === 0) break;
    pages.push(page.packets);
    before = page.packets[0].id;
    if (page.matching <= page.packets.length) break;
  }
  return pages.reverse().flat();
}
