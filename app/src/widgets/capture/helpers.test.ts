import { describe, expect, it } from 'vitest';
import {
  addressFilter,
  bytesOf,
  formatBytes,
  formatDuration,
  hexRows,
  isSettings,
  readable,
  sinceStart,
  tcpdumpCommand,
  tone,
  type CaptureSettings,
} from './capture';

const settings: CaptureSettings = {
  interface_id: '{1}',
  filter: 'port 53',
  promiscuous: false,
  snapshot: 128,
  stop_packets: 100,
  stop_seconds: null,
  stop_megabytes: 100,
  save: true,
  folder: 'C:\\Logs\\Captures',
};

describe('Packet Capture helpers', () => {
  it('gives the tcpdump command that does the same', () => {
    expect(tcpdumpCommand(settings, 'Wi-Fi 2')).toBe(
      'tcpdump -i "Wi-Fi 2" -p -s 128 -c 100 -w capture.pcap "port 53"',
    );
    const everything = {
      ...settings,
      filter: ' ',
      promiscuous: true,
      snapshot: null,
      stop_packets: null,
      save: false,
    };
    expect(tcpdumpCommand(everything, 'Ethernet')).toBe('tcpdump -i Ethernet');
  });

  it('uses only kept settings it can read', () => {
    expect(isSettings(settings)).toBe(true);
    expect(isSettings({ ...settings, snapshot: 'all' })).toBe(false);
    expect(isSettings({ filter: '' })).toBe(false);
    expect(isSettings(null)).toBe(false);
  });

  it('picks out bytes across rows', () => {
    const rows = hexRows(
      Array.from({ length: 20 }, (_, i) => 65 + i),
      14,
      18,
    );
    expect(rows.map((row) => row.offset)).toEqual(['0000', '0010']);
    expect(rows[0].hex[1]).toBe('4f 50 ');
    expect(rows[1].text).toEqual(['', 'QR', 'ST']);
    expect(hexRows([65])[0].text).toEqual(['', '', 'A']);
  });

  it('shows data as text, with dots for the rest', () => {
    expect(readable(bytesOf('47455420c3a90d0a00ff'))).toBe('GET é\n..');
  });

  it('names addresses as display filters do', () => {
    expect(addressFilter('10.0.0.1')).toBe('ip.addr == 10.0.0.1');
    expect(addressFilter('fe80::1')).toBe('ipv6.addr == fe80::1');
    expect(addressFilter('00:1b:54:aa:bb:8c')).toBe('eth.addr == 00:1b:54:aa:bb:8c');
  });

  it('colours packets without the styles of links and buttons', () => {
    const packet = (protocol: string) =>
      tone({
        id: 1,
        time_us: 0,
        source: '',
        destination: '',
        protocol,
        length: 1,
        info: '',
        stream: null,
        note: null,
      });
    expect(['ARP', 'LLDP', 'DNS', 'TCP'].map(packet)).toEqual([
      'neighbor',
      'neighbor',
      'name',
      'plain',
    ]);
  });

  it('formats sizes and times', () => {
    expect([512, 1434, 300 * 1024].map(formatBytes)).toEqual(['512 B', '1.4 KB', '300 KB']);
    expect([400_000, 12e6, 185e6, 7800e6].map(formatDuration)).toEqual([
      '0.4 s',
      '12 s',
      '3 min 5 s',
      '2 h 10 min',
    ]);
    expect(sinceStart(1_767_225_612_003_456, 1_767_225_600_000_000)).toBe('12.003456');
  });
});
