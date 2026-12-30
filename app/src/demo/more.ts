// The demo's other tools, for the pictures in the website's documentation
// (docs/docs.html, taken by scripts/docs-pictures.mjs).

import type { FakeServiceClient } from '../lib/service/fake-client';
import type { Adapter } from '../widgets/ip-config/adapters';
import type { LookupReply } from '../widgets/dns/dns';
import type { HostsState } from '../widgets/hosts/hosts';
import type { PingState } from '../widgets/ping/ping';
import type { PortCheckState } from '../widgets/ports/ports';
import type { FirewallState } from '../widgets/quick/firewall';
import type { SharingState } from '../widgets/sharing/sharing';
import type { SpeedState } from '../widgets/speed/speed';
import type { SyslogMessage, SyslogState } from '../widgets/syslog/syslog';
import type { TrafficState } from '../widgets/traffic/traffic';
import type { WifiState } from '../widgets/wifi/wifi';
import type { WolState } from '../widgets/wol/wol';

const now = Date.now();
const MINUTE = 60_000;

/** A value that wanders the same way every time, so pictures don't change. */
const wander = (step: number) => Math.sin(step * 1.7) * 0.5 + Math.sin(step * 0.45) * 0.5;

const history = (average: number) =>
  Array.from({ length: 60 }, (_, i) => Math.max(1, Math.round(average * (1 + wander(i) * 0.3))));

const ping: PingState = {
  running: true,
  interval_ms: 1000,
  targets: [
    { id: 1, target: '192.168.50.100', address: '192.168.50.100', sent: 312, received: 312, last_ms: 2, average_ms: 2, history: history(4), started_at: now - 5 * MINUTE },
    { id: 2, target: 'ap-lobby.lab.local', address: '192.168.50.101', sent: 312, received: 309, last_ms: 6, average_ms: 7, history: history(7), started_at: now - 5 * MINUTE },
    { id: 3, target: '10.0.0.1', address: '10.0.0.1', sent: 312, received: 312, last_ms: 11, average_ms: 12, history: history(12), started_at: now - 5 * MINUTE },
  ],
};

const ports: PortCheckState = {
  running: false,
  host: '192.168.50.100',
  address: '192.168.50.100',
  protocol: 'tcp',
  ports: [22, 23, 80, 443, 3389],
  results: [
    { port: 22, status: 'open', service: 'SSH', title: null, time_ms: 2 },
    { port: 23, status: 'closed', service: 'Telnet', title: null, time_ms: 2 },
    { port: 80, status: 'closed', service: 'HTTP', title: null, time_ms: 3 },
    { port: 443, status: 'open', service: 'HTTPS', title: 'Cisco Catalyst 9300', time_ms: 4 },
    { port: 3389, status: 'filtered', service: 'RDP', title: null, time_ms: null },
  ],
};

const syslog: SyslogState = {
  running: true,
  adapter_id: '{lab}',
  address: '192.168.50.1',
  saving: { enabled: true, folder: 'C:\\Logs\\Syslog', new_file: 'every_day', keep_days: 30 },
  writing: { name: 'syslog-2026-12-30.log', size: 48_200 },
  save_failed: false,
};

const messages: SyslogMessage[] = (
  [
    ['core-sw1', 'notice', '%LINK-3-UPDOWN: Interface Gi1/0/12, changed state to up'],
    ['core-sw1', 'warning', '%SPANTREE-2-ROOTGUARD_BLOCK: Root guard blocking port Gi1/0/24'],
    ['ap-lobby', 'info', 'hostapd: ath0: STA associated'],
    ['edge-fw', 'error', 'IPsec tunnel to branch-2 is down'],
    ['core-sw1', 'notice', '%SYS-5-CONFIG_I: Configured from console by admin'],
    ['edge-fw', 'info', 'IPsec tunnel to branch-2 is up'],
  ] as const
).map(([device, severity, text], index) => ({
  id: index + 1,
  received_at: now - (6 - index) * 21_000,
  from: '192.168.50.100',
  device,
  severity,
  facility: 23,
  text,
}));

const firewall: FirewallState = {
  groups: [
    { group: 'remote_desktop', enabled: true },
    { group: 'file_sharing', enabled: false },
    { group: 'network_discovery', enabled: true },
  ],
  open_ports: [{ protocol: 'tcp', port: 8080, name: 'Web test' }],
};

const wol: WolState = {
  devices: [
    { id: 1, name: 'Lab PC 3', mac: '70-85-C2-11-22-44', address: '192.168.50.255', port: 9, last_woken_at: now - 4 * MINUTE },
    { id: 2, name: 'Backup server', mac: '00-11-32-9A-BC-DE', address: '192.168.50.255', port: 9, last_woken_at: null },
  ],
};

const record = (value: string) => ({ record_type: 'A', value, ttl: 300 });
const lookup: LookupReply = {
  query: 'intranet.example.com',
  record_type: 'A',
  answers: [
    { server: '10.0.0.1', system: true, status: 'answer', records: [record('192.168.50.10')], time_ms: 3, detail: null },
    { server: '1.1.1.1', system: false, status: 'answer', records: [record('203.0.113.20')], time_ms: 12, detail: null },
    { server: '8.8.8.8', system: false, status: 'answer', records: [record('203.0.113.20')], time_ms: 18, detail: null },
  ],
};

const traffic: TrafficState = {
  adapters: ['{wifi}', '{lab}'].map((adapter_id) => {
    const speeds = Array.from({ length: 60 }, (_, i) => ({
      received_bps: Math.round(46e6 * (1 + wander(i) * 0.6)),
      sent_bps: Math.round(8e6 * (1 + wander(i + 20) * 0.6)),
    }));
    return { adapter_id, now: speeds[59], received_today: 3.4e9, sent_today: 0.62e9, history: speeds };
  }),
};

const near = (ssid: string, signal: number, frequency_mhz: number, channel: number, connected = false) => ({
  ssid,
  signal,
  frequency_mhz,
  channel,
  security: 'wpa2_personal' as const,
  connected,
});
const wifi: WifiState = {
  adapter: 'Wi-Fi',
  connection: { ssid: 'Lab-Staff', signal: 86, frequency_mhz: 5180, channel: 36, width_mhz: 80, link_mbps: 867, security: 'wpa2_personal', generation: 6 },
  networks: [
    near('Lab-Staff', 86, 5180, 36, true),
    near('Lab-Guest', 71, 2437, 6),
    near('Lab-IoT', 64, 2437, 6),
    near('Warehouse', 42, 2437, 6),
    near('Meeting room', 38, 2412, 1),
  ],
};

const hosts: HostsState = {
  version: '1',
  entries: [
    { line: 21, enabled: true, address: '192.168.50.10', names: ['intranet.lab.local'], comment: null },
    { line: 22, enabled: true, address: '192.168.50.120', names: ['printer.lab.local'], comment: null },
    { line: 23, enabled: false, address: '10.20.0.15', names: ['staging.lab.local'], comment: null },
  ],
};

const speed: SpeedState = {
  test: {
    request: { server: '192.168.50.10', port: 5201, protocol: 'tcp', seconds: 10, streams: 4, reverse: false },
    status: 'done',
    per_second: Array.from({ length: 10 }, (_, i) => 932e6 + wander(i) * 14e6),
    average_bps: 934e6,
    sent_bytes: 1.17e9,
    retransmits: 3,
    lost_percent: null,
    jitter_ms: null,
    error: null,
  },
  server: { running: false, port: 5201, tests: [], error: null },
};

const sharing: SharingState = {
  on: true,
  from: '{wifi}',
  to: '{lab}',
  address: '192.168.50.1',
  devices: 2,
  dhcp_paused: true,
};

export function respondMore(service: FakeServiceClient, adapters: Adapter[]): void {
  service.respond('ping.state', ping);
  service.respond('trace.state', {
    running: false,
    target: null,
    address: null,
    max_hops: 30,
    hops: [],
    reached: false,
  });
  service.respond('ports.state', ports);
  service.respond('syslog.state', syslog);
  service.respond('syslog.messages', { messages });
  service.respond('firewall.state', firewall);
  service.respond('wol.state', wol);
  service.respond('dns.lookup', lookup);
  service.respond('traffic.state', traffic);
  service.respond('wifi.state', wifi);
  service.respond('hosts.state', hosts);
  service.respond('speed.state', speed);
  service.respond('sharing.state', sharing);
  if (location.hash.includes('/extra-ip/')) {
    const [lab, ...others] = adapters;
    const extra = [
      { address: '192.168.1.250', prefix: 24 },
      { address: '172.16.0.250', prefix: 24 },
    ];
    service.respond('ip_config.adapters', {
      adapters: [{ ...lab, addresses: [...lab.addresses, ...extra] }, ...others],
    });
  }
}
