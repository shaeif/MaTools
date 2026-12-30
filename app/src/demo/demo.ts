// Demo widgets for pictures and the README's animation: the real widgets
// on a made-up lab network, served by the dev server at /demo/ (never part
// of the app). Nothing reaches the MaTools Service or the PC.

import { mount } from 'svelte';
import App from '../App.svelte';
import { FakeServiceClient } from '../lib/service/fake-client';
import { FakeWidgetWindow } from '../lib/window/fake-window';
import type { Adapter } from '../widgets/ip-config/adapters';
import type { DhcpState, LeaseInfo } from '../widgets/dhcp/dhcp';
import type { TftpState, Transfer } from '../widgets/tftp/tftp';
import type { Device, ScanState } from '../widgets/scanner/scanner';
import type { CaptureState, Packet, PacketsRequest } from '../widgets/capture/capture';
import type { NeighborsState } from '../widgets/neighbors/neighbors';
import type { RoutingState } from '../widgets/routing/routing';
import { newRule, type Rule } from '../widgets/routing/rules';
import { respondMore } from './more';
import '../app.css';

const now = Date.now();
const LAB = '{lab}';

const adapters: Adapter[] = [
  {
    id: LAB,
    name: 'Ethernet 2',
    description: 'Realtek USB GbE Family Controller',
    connected: true,
    speed_bps: 1_000_000_000,
    mac: '00-E0-4C-68-12-34',
    dhcp: false,
    addresses: [{ address: '192.168.50.1', prefix: 24 }],
    gateway: null,
    dns: [],
    dns_automatic: false,
  },
  {
    id: '{wifi}',
    name: 'Wi-Fi',
    description: 'Intel(R) Wi-Fi 6 AX201 160MHz',
    connected: true,
    speed_bps: 866_700_000,
    mac: '3C-58-C2-9A-7B-10',
    dhcp: true,
    addresses: [{ address: '10.0.0.23', prefix: 24 }],
    gateway: '10.0.0.1',
    dns: ['10.0.0.1'],
    dns_automatic: true,
  },
];

const leases: LeaseInfo[] = [
  { mac: '70-0F-6A-11-22-33', address: '192.168.50.100', hostname: 'core-sw1', expires_at: now + 3_400_000, reserved: false },
  { mac: '24-5A-4C-44-55-66', address: '192.168.50.101', hostname: 'ap-lobby', expires_at: now + 3_100_000, reserved: false },
  { mac: '9C-8E-99-77-88-99', address: '192.168.50.120', hostname: 'printer-2f', expires_at: now + 3_550_000, reserved: true },
];

const dhcp: DhcpState = {
  running: true,
  address: '192.168.50.1',
  active_leases: leases.length,
  foreign_server: null,
  last_client: leases[0],
  settings: {
    adapter_id: LAB,
    pool_start: '192.168.50.100',
    pool_end: '192.168.50.150',
    prefix: 24,
    lease_seconds: 3600,
    router: '192.168.50.1',
    dns: ['1.1.1.1', '8.8.8.8'],
    domain: 'lab.local',
    wins: null,
    options: [{ code: 150, kind: 'addresses', value: '192.168.50.1' }],
    reservations: [{ mac: '9C-8E-99-77-88-99', address: '192.168.50.120', name: 'printer-2f' }],
    reserved_only: false,
    authoritative: true,
  },
};

const transfers: Transfer[] = [
  { id: 3, client: '192.168.50.100', file: 'cat9k_iosxe.17.12.04.SPA.bin', direction: 'download', size: 1_204_000_000, transferred: 1_204_000_000, status: 'done', error: null, started_at: now - 600_000 },
  { id: 2, client: '192.168.50.101', file: 'configs/ap-lobby.cfg', direction: 'upload', size: 18_432, transferred: 18_432, status: 'done', error: null, started_at: now - 900_000 },
];

const files: TftpState = {
  running: true,
  address: '192.168.50.1',
  host_key: null,
  transfers,
  settings: {
    adapter_id: LAB,
    root: 'C:\\Firmware',
    allow_uploads: true,
    allow_overwrite: false,
    protocol: 'http',
    user_name: '',
    password: '',
  },
};

const devices: Device[] = [
  { address: '192.168.50.1', mac: '00-E0-4C-68-12-34', response_ms: 0, found_by: 'ping', open_ports: [80], hostname: 'TECH-LAPTOP', vendor: 'Realtek', web_title: 'Index of /', other_macs: [] },
  { address: '192.168.50.100', mac: '70-0F-6A-11-22-33', response_ms: 2, found_by: 'ping', open_ports: [22, 443], hostname: 'core-sw1.lab.local', vendor: 'Cisco Systems', web_title: 'Cisco Catalyst 9300', other_macs: [] },
  { address: '192.168.50.101', mac: '24-5A-4C-44-55-66', response_ms: 3, found_by: 'ping', open_ports: [22, 443], hostname: 'ap-lobby', vendor: 'Ubiquiti Inc', web_title: 'UniFi', other_macs: [] },
  { address: '192.168.50.120', mac: '9C-8E-99-77-88-99', response_ms: 4, found_by: 'tcp', open_ports: [80, 443, 9100], hostname: 'printer-2f', vendor: 'HP Inc.', web_title: 'HP LaserJet M507', other_macs: [] },
  { address: '192.168.50.130', mac: '00-1B-17-AA-BB-CC', response_ms: 1, found_by: 'ping', open_ports: [443], hostname: null, vendor: 'Palo Alto Networks', web_title: 'GlobalProtect Portal', other_macs: [] },
];

const scan: ScanState = {
  running: false,
  settings: { target: '192.168.50.0/24', ports: [22, 80, 443, 3389, 9100], concurrency: 64 },
  progress: { checked: 254, total: 254, found: devices.length },
  devices,
  unanswered: [],
  unanswered_capped: false,
  started_at: now - 9_000,
  finished_at: now - 1_000,
  stopped: false,
};

const talk = (number: number) => ({ tcp: true, number });
const captured: Packet[] = (
  [
    [0, '192.168.50.120', '192.168.50.1', 'DNS', 77, 'query A update.lab.local', null, null],
    [812, '192.168.50.1', '192.168.50.120', 'DNS', 93, 'answer A update.lab.local: 192.168.50.10', null, null],
    [1_450, '192.168.50.120', '192.168.50.10', 'TCP', 66, '51514 → 443 [SYN] win 64240', talk(0), null],
    [1_905, '192.168.50.10', '192.168.50.120', 'TCP', 66, '443 → 51514 [SYN, ACK] ack 2871 win 65535', talk(0), null],
    [1_960, '192.168.50.120', '192.168.50.10', 'TCP', 54, '51514 → 443 [ACK] ack 9012 win 513', talk(0), null],
    [2_410, '192.168.50.120', '192.168.50.10', 'TLS', 571, '51514 → 443 client hello for update.lab.local', talk(0), null],
    [3_122, '192.168.50.10', '192.168.50.120', 'TLS', 1514, '443 → 51514 server hello', talk(0), null],
    [240_318, '192.168.50.10', '192.168.50.120', 'TLS', 1514, '443 → 51514 server hello', talk(0), 'retransmission'],
    [240_702, '192.168.50.120', '192.168.50.10', 'TLS', 134, '51514 → 443 application data', talk(0), null],
    [410_006, '70:0f:6a:11:22:33', 'ff:ff:ff:ff:ff:ff', 'ARP', 60, 'who has 192.168.50.101? tell 192.168.50.100', null, null],
    [410_391, '24:5a:4c:44:55:66', '70:0f:6a:11:22:33', 'ARP', 60, '192.168.50.101 is at 24:5a:4c:44:55:66', null, null],
    [502_118, '192.168.50.1', '192.168.50.101', 'ICMP', 74, 'echo request id 1 seq 41', null, null],
    [503_240, '192.168.50.101', '192.168.50.1', 'ICMP', 74, 'echo reply id 1 seq 41', null, null],
    [611_734, '192.168.50.100', '192.168.50.1', 'Syslog', 128, '<189>%LINK-3-UPDOWN: Interface Gi1/0/12, changed state to up', null, null],
    [702_055, '192.168.50.101', '255.255.255.255', 'DHCP', 342, 'discover from 24:5a:4c:44:55:66', null, null],
    [703_418, '192.168.50.1', '192.168.50.101', 'DHCP', 342, 'offer 192.168.50.101 to 24:5a:4c:44:55:66', null, null],
    [820_667, '192.168.50.120', '192.168.50.130', 'TCP', 66, '51520 → 8443 [SYN] win 64240', talk(1), null],
    [821_090, '192.168.50.130', '192.168.50.120', 'TCP', 54, '8443 → 51520 [RST, ACK] ack 7734 win 0', talk(1), 'reset'],
  ] as const
).map(([at, source, destination, protocol, length, info, stream, note], index) => ({
  id: index + 1,
  time_us: now * 1000 + at,
  source,
  destination,
  protocol,
  length,
  info,
  stream,
  note,
}));

const capture: CaptureState = {
  npcap: true,
  running: true,
  settings: {
    interface_id: LAB,
    filter: 'net 192.168.50.0/24 or arp',
    promiscuous: true,
    snapshot: null,
    stop_packets: null,
    stop_seconds: null,
    stop_megabytes: 100,
    save: true,
    folder: 'C:\\Logs\\Captures',
  },
  run: 1,
  started_ms: now,
  ended_ms: null,
  ended: null,
  packets: captured.length,
  bytes: captured.reduce((sum, packet) => sum + packet.length, 0),
  dropped: 0,
  file: { folder: 'C:\\Logs\\Captures', name: 'capture-2026-12-30-094207.pcap', size: 5_300 },
  opened: null,
  kept: captured.length,
  partial: false,
};

const neighbors: NeighborsState = {
  npcap: true,
  listening: true,
  adapter_id: LAB,
  protocols: ['lldp', 'cdp'],
  announce: false,
  error: null,
  neighbors: [
    {
      id: 'core-sw1',
      mac: '70-0F-6A-11-22-8C',
      chassis: '70-0F-6A-11-22-00',
      name: 'core-sw1.lab.local',
      port: 'Gi1/0/12',
      port_description: 'GigabitEthernet1/0/12',
      management: ['192.168.50.100'],
      native_vlan: 50,
      voice_vlan: 150,
      platform: 'cisco C9300-48P',
      software: 'Cisco IOS XE Software, Version 17.12.04',
      capabilities: ['Bridge', 'Router'],
      full_duplex: true,
      speed_mbps: 1000,
      poe: '15.4 W',
      location: 'Comms room 2F',
      protocols: ['lldp', 'cdp'],
      last_heard_ms: now - 12_000,
      expires_ms: now + 168_000,
    },
  ],
};

const route = {
  gateway: null,
  interface: 7,
  metric: 256,
  persistent: false,
  kind: 'system' as const,
};
const routing: RoutingState = {
  interfaces: [
    { interface: 1, adapter_id: null, name: 'Loopback Pseudo-Interface 1', connected: true, forwarding: false, metric: 75, automatic_metric: true },
    { interface: 7, adapter_id: LAB, name: 'Ethernet 2', connected: true, forwarding: true, metric: 25, automatic_metric: true },
    { interface: 16, adapter_id: '{wifi}', name: 'Wi-Fi', connected: true, forwarding: true, metric: 30, automatic_metric: false },
  ],
  routes: [
    { ...route, destination: '0.0.0.0', prefix: 0, gateway: '10.0.0.1', interface: 16, metric: 0, kind: 'dhcp' },
    { ...route, destination: '10.0.0.0', prefix: 24, interface: 16 },
    { ...route, destination: '10.0.0.23', prefix: 32, interface: 16 },
    { ...route, destination: '10.20.0.0', prefix: 16, gateway: '192.168.50.100', metric: 1, persistent: true, kind: 'manual' },
    { ...route, destination: '127.0.0.0', prefix: 8, interface: 1 },
    { ...route, destination: '172.16.40.0', prefix: 24, gateway: '192.168.50.100', metric: 5, kind: 'manual' },
    { ...route, destination: '192.168.50.0', prefix: 24 },
    { ...route, destination: '192.168.50.1', prefix: 32 },
    { ...route, destination: '224.0.0.0', prefix: 4 },
  ],
};
const rules: Rule[] = [
  { ...newRule(), name: 'Core Networking - DHCP (DHCP-In)', group: '@', protocol: 17, local_ports: '68' },
  { ...newRule(), name: 'Remote Desktop - User Mode (TCP-In)', group: '@', local_ports: '3389', enabled: false },
  { ...newRule(), name: 'Web test', local_ports: '8080' },
  { ...newRule(), name: 'Block old printer', direction: 'outbound', allow: false, protocol: 256, remote_addresses: '192.168.50.121' },
];

/** With `?play`: the scan, a download and the switch arrive over a few seconds. */
const playing = new URLSearchParams(location.search).has('play');

function demoService(): FakeServiceClient {
  const service = new FakeServiceClient({
    state: 'connected',
    version: '0.2.18',
    // ?store: as the Microsoft Store version, which has no service.
    inApp: new URLSearchParams(location.search).has('store'),
    permission: 'administrator',
  });
  service.setServerRunning('dhcp', true);
  service.setServerRunning('tftp', true);
  service.respond('ip_config.adapters', { adapters });
  service.respond('ip_config.presets', {
    presets: [
      { id: 'p1', name: 'Switch bench', address: { mode: 'static', address: '192.168.1.10', prefix: 24, gateway: null }, dns: null },
      { id: 'p2', name: 'Site LAN', address: { mode: 'dhcp' }, dns: null },
    ],
  });
  service.respond('firewall.ping', {
    allowed: true,
    profiles: { domain: true, private: true, public: false },
    ipv6: true,
  });
  service.respond('dhcp.state', dhcp);
  service.respond('dhcp.leases', { leases });
  service.respond('tftp.state', files);
  service.respond('scanner.state', scan);
  service.respond('neighbors.state', neighbors);
  service.respond('capture.state', capture);
  service.respond('capture.interfaces', {
    interfaces: [
      { id: LAB, name: 'Ethernet 2', description: 'Realtek USB GbE Family Controller', address: '192.168.50.1', connected: true, loopback: false },
    ],
  });
  service.respond('capture.packets', ({ after, before }: PacketsRequest) => {
    const packets = captured.filter((p) => p.id > after && (!before || p.id < before));
    return { run: 1, packets, matching: packets.length };
  });
  service.respond('routing.state', routing);
  service.respond('firewall.rules', { rules });
  respondMore(service, adapters);
  if (playing) play(service);
  return service;
}

function play(service: FakeServiceClient): void {
  const at = (ms: number, step: () => void) => setTimeout(step, ms);
  const begin = 600;

  // IP Scanner: 254 addresses, devices as they answer.
  service.respond('scanner.state', {
    ...scan,
    running: true,
    progress: { checked: 0, total: 254, found: 0 },
    devices: [],
    finished_at: null,
  });
  let found = 0;
  for (let step = 1; step <= 20; step += 1) {
    at(begin + step * 200, () => {
      const checked = Math.round((254 * step) / 20);
      while (found < devices.length && Number(devices[found].address.split('.')[3]) <= checked) {
        service.emit('scanner.found', devices[found]);
        found += 1;
      }
      if (step === 20) {
        for (; found < devices.length; found += 1) service.emit('scanner.found', devices[found]);
        service.emit('scanner.changed', { ...scan, finished_at: Date.now() });
      } else {
        service.emit('scanner.progress', { checked, total: 254, found });
      }
    });
  }

  // File Server: the switch downloads its new firmware over HTTP.
  const size = 1_204_000_000;
  const download: Transfer = {
    id: 4,
    client: '192.168.50.100',
    file: 'cat9k_iosxe.17.15.01.SPA.bin',
    direction: 'download',
    size,
    transferred: 0,
    status: 'active',
    error: null,
    started_at: now,
  };
  for (let step = 0; step <= 18; step += 1) {
    at(begin + 300 + step * 250, () =>
      service.emit('tftp.transfer', {
        ...download,
        transferred: Math.round((size * step) / 18),
        status: step === 18 ? 'done' : 'active',
      }),
    );
  }

  // Neighbors: listening, then the switch announces itself.
  service.respond('neighbors.state', { ...neighbors, neighbors: [] });
  at(begin + 2200, () => service.emit('neighbors.changed', neighbors));
}

// The first-run tip about the tray icon isn't part of the picture.
localStorage.setItem('matools.tip.tray.dismissed', '1');

mount(App, {
  target: document.getElementById('app')!,
  props: { client: demoService(), window: new FakeWidgetWindow() },
});
