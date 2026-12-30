import { afterEach, describe, expect, it, vi } from 'vitest';
import { screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import type { Adapter } from '../ip-config/adapters';
import {
  CHANGED,
  SET_ANNOUNCE,
  SET_PROTOCOLS,
  START,
  STATE,
  STOP,
  type Neighbor,
  type NeighborsState,
} from './neighbors';

const NOW = Date.UTC(2026, 11, 4, 12, 0, 0);
const ETHERNET = '{eth}';

const ethernet: Adapter = {
  id: ETHERNET,
  name: 'Ethernet',
  description: 'Intel I219-V',
  connected: true,
  speed_bps: 1e9,
  mac: null,
  dhcp: true,
  addresses: [{ address: '192.168.50.23', prefix: 24 }],
  gateway: '192.168.50.1',
  dns: [],
  dns_automatic: true,
};

const switchNeighbor: Neighbor = {
  id: '001b54aabb8c',
  mac: '00:1b:54:aa:bb:8c',
  chassis: '00:1b:54:aa:bb:80',
  name: 'core-sw-01',
  port: 'Gi1/0/12',
  port_description: 'GigabitEthernet1/0/12',
  management: ['192.168.50.2'],
  native_vlan: 50,
  voice_vlan: 150,
  platform: 'cisco WS-C2960X-48FPD-L',
  software: 'IOS 15.2(7)E8',
  capabilities: ['Switch', 'IGMP'],
  full_duplex: true,
  speed_mbps: 1000,
  poe: '15.4 W available (LLDP-MED)',
  location: 'Rack B3, 2nd floor',
  protocols: ['lldp', 'cdp'],
  last_heard_ms: NOW - 12_000,
  expires_ms: NOW + 168_000,
};

const phone: Neighbor = {
  ...switchNeighbor,
  id: '001122334455',
  mac: '00:11:22:33:44:55',
  chassis: null,
  name: 'SEP001122334455',
  port: 'Port 1',
  port_description: 'Port 1',
  management: [],
  native_vlan: null,
  voice_vlan: null,
  platform: 'Cisco IP Phone 8841',
  capabilities: ['Phone', 'Host'],
  full_duplex: null,
  speed_mbps: null,
  poe: null,
  location: null,
  protocols: ['cdp'],
  last_heard_ms: NOW - 41_000,
};

const idle: NeighborsState = {
  npcap: true,
  listening: false,
  adapter_id: null,
  protocols: ['lldp', 'cdp', 'mndp', 'sonmp'],
  neighbors: [],
  announce: false,
  error: null,
};

const heard: NeighborsState = {
  ...idle,
  listening: true,
  adapter_id: ETHERNET,
  neighbors: [switchNeighbor, phone],
};

function open(
  state: NeighborsState = idle,
  permission: 'administrator' | 'not_approved' = 'administrator',
) {
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(NOW);
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.setPermission(permission);
  service.respond(STATE, state);
  service.respond('ip_config.adapters', { adapters: [ethernet] });
  service.respond(START, { ...idle, listening: true, adapter_id: ETHERNET });
  service.respond(STOP, { ...heard, listening: false });
  service.respond(SET_PROTOCOLS, (params: unknown) => ({
    ...state,
    protocols: (params as { protocols: string[] }).protocols,
  }));
  service.respond(SET_ANNOUNCE, (params: unknown) => ({
    ...state,
    announce: (params as { on: boolean }).on,
  }));
  service.respond('ping.state', { targets: [], interval_ms: 1000, running: true });
  service.respond('ping.add', { targets: [], interval_ms: 1000, running: true });
  const rendered = renderWidgetWindow(tools.neighbors, 'large', { service });
  return { service, window: rendered.window, user: userEvent.setup() };
}

const listeningSwitch = () => screen.getByRole('button', { name: 'Listening' });

afterEach(() => vi.useRealTimers());

describe('Neighbor Discovery', () => {
  it('is a widget titled Neighbor Discovery', () => {
    open();

    expect(screen.getByRole('region', { name: 'Neighbor Discovery widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Neighbor Discovery' })).toBeInTheDocument();
  });

  it('starts listening on the chosen adapter', async () => {
    const { service, user } = open();
    await waitFor(() => expect(listeningSwitch()).toBeEnabled());

    await user.click(listeningSwitch());

    expect(service.recordedRequests.find((r) => r.method === START)?.params).toEqual({
      adapter_id: ETHERNET,
    });
    await waitFor(() => expect(listeningSwitch()).toHaveAttribute('aria-pressed', 'true'));
    expect(screen.getByText(/Listening… switches announce/)).toBeInTheDocument();
  });

  it('stops listening', async () => {
    const { service, user } = open(heard);
    await waitFor(() => expect(listeningSwitch()).toHaveAttribute('aria-pressed', 'true'));

    await user.click(listeningSwitch());

    expect(service.recordedRequests.some((r) => r.method === STOP)).toBe(true);
    await waitFor(() => expect(listeningSwitch()).toHaveAttribute('aria-pressed', 'false'));
  });

  it('lists each neighbor once with its port, protocols and when it was heard', async () => {
    open(heard);

    const list = await screen.findByRole('list', { name: 'Neighbors heard' });
    const rows = within(list).getAllByRole('button');
    expect(rows).toHaveLength(2);
    expect(rows[0]).toHaveTextContent('core-sw-01');
    expect(rows[0]).toHaveTextContent('port Gi1/0/12');
    expect(rows[0]).toHaveTextContent('LLDP');
    expect(rows[0]).toHaveTextContent('CDP');
    expect(rows[0]).toHaveTextContent('12 s ago');
    expect(rows[1]).toHaveTextContent('41 s ago');
  });

  it('shows the details of the selected neighbor', async () => {
    const { user } = open(heard);

    const detail = await screen.findByRole('region', { name: 'Details of core-sw-01' });
    expect(detail).toHaveTextContent('core-sw-01 · via LLDP and CDP');
    expect(detail).toHaveTextContent('expires in 168 s');
    const value = (label: string) =>
      within(detail).getByText(label).nextElementSibling?.textContent;
    expect(value('Switch port')).toBe('GigabitEthernet1/0/12');
    expect(value('Management IP')).toBe('192.168.50.2');
    expect(value('Native VLAN')).toBe('50');
    expect(value('Voice VLAN')).toBe('150');
    expect(value('Platform')).toBe('cisco WS-C2960X-48FPD-L');
    expect(value('Software')).toBe('IOS 15.2(7)E8');
    expect(value('Capabilities')).toBe('Switch, IGMP');
    expect(value('Duplex / speed')).toBe('Full · 1 Gbps');
    expect(value('PoE')).toBe('15.4 W available (LLDP-MED)');
    expect(value('Location')).toBe('Rack B3, 2nd floor');

    await user.click(screen.getByRole('button', { name: /SEP001122334455/ }));

    const phoneDetail = screen.getByRole('region', { name: 'Details of SEP001122334455' });
    expect(within(phoneDetail).queryByText('Location')).not.toBeInTheDocument();
  });

  it('follows neighbors heard and expired', async () => {
    const { service } = open({ ...heard, neighbors: [] });
    await screen.findByText(/Listening… switches announce/);

    service.emit(CHANGED, { ...heard, neighbors: [switchNeighbor] });
    const list = await screen.findByRole('list', { name: 'Neighbors heard' });
    expect(within(list).getAllByRole('button')).toHaveLength(1);

    service.emit(CHANGED, { ...heard, neighbors: [] });
    await waitFor(() =>
      expect(screen.queryByRole('list', { name: 'Neighbors heard' })).not.toBeInTheDocument(),
    );
  });

  it('turns protocols on and off', async () => {
    const { service, user } = open();
    const cdp = await screen.findByRole('button', { name: 'CDP' });
    await waitFor(() => expect(cdp).toHaveAttribute('aria-pressed', 'true'));

    await user.click(cdp);

    expect(service.recordedRequests.find((r) => r.method === SET_PROTOCOLS)?.params).toEqual({
      protocols: ['lldp', 'mndp', 'sonmp'],
    });
    await waitFor(() => expect(cdp).toHaveAttribute('aria-pressed', 'false'));
  });

  it('has a button for each protocol, on or off as listened to', async () => {
    open();

    const group = await screen.findByRole('group', { name: 'Protocols' });
    const chips = within(group).getAllByRole('button');
    expect(chips.map((chip) => chip.textContent)).toEqual([
      'LLDP',
      'CDP',
      'EDP',
      'FDP',
      'MNDP',
      'SONMP',
    ]);
    await waitFor(() =>
      expect(chips.map((chip) => chip.getAttribute('aria-pressed'))).toEqual([
        'true',
        'true',
        'false',
        'false',
        'true',
        'true',
      ]),
    );
  });

  it('turns EDP on', async () => {
    const { service, user } = open();
    const edp = await screen.findByRole('button', { name: 'EDP' });
    await waitFor(() => expect(edp).toBeEnabled());

    await user.click(edp);

    expect(service.recordedRequests.find((r) => r.method === SET_PROTOCOLS)?.params).toEqual({
      protocols: ['lldp', 'cdp', 'mndp', 'sonmp', 'edp'],
    });
    await waitFor(() => expect(edp).toHaveAttribute('aria-pressed', 'true'));
  });

  it('explains a missing Npcap and links to its download', async () => {
    const { window, user } = open({ ...idle, npcap: false });

    const note = await screen.findByRole('note');
    expect(note).toHaveTextContent('Npcap is not installed');
    expect(note).toHaveTextContent('MikroTik neighbors (MNDP) are still heard without it');

    await user.click(within(note).getByRole('button', { name: 'Download Npcap' }));

    expect(window.npcapDownloadOpens).toBe(1);
  });

  it('listens for MNDP without Npcap', async () => {
    const { service, user } = open({ ...idle, npcap: false });
    await waitFor(() => expect(listeningSwitch()).toBeEnabled());

    await user.click(listeningSwitch());

    expect(service.recordedRequests.map((r) => r.method)).toContain(START);
  });

  it('says when MNDP cannot be heard while listening', async () => {
    open({
      ...idle,
      listening: true,
      error: "MikroTik neighbors (MNDP) can't be heard: another program is using UDP port 5678.",
    });

    expect(await screen.findByRole('alert')).toHaveTextContent('UDP port 5678');
  });

  it('says why listening could not start', async () => {
    const { service, user } = open();
    service.respond(START, () => {
      throw new ServiceError('capture_failed', 'no');
    });
    await waitFor(() => expect(listeningSwitch()).toBeEnabled());

    await user.click(listeningSwitch());

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Listening could not be started on that adapter.',
    );
  });

  describe('announcing this PC', () => {
    const announceSwitch = () =>
      screen.getByRole('button', { name: /Announce this PC \(send LLDP\)/ });

    it('turns announcing on and shows it on', async () => {
      const { service, user } = open(heard);
      await waitFor(() => expect(announceSwitch()).toBeEnabled());
      expect(announceSwitch()).toHaveAttribute('aria-pressed', 'false');

      await user.click(announceSwitch());

      expect(service.recordedRequests.find((r) => r.method === SET_ANNOUNCE)?.params).toEqual({
        on: true,
      });
      await waitFor(() => expect(announceSwitch()).toHaveAttribute('aria-pressed', 'true'));
    });

    it('needs Npcap', async () => {
      open({ ...heard, npcap: false });

      await waitFor(() => expect(announceSwitch()).toHaveTextContent('Needs Npcap'));
      expect(announceSwitch()).toBeDisabled();
    });
  });

  describe('neighbor actions', () => {
    const button = (name: string) => screen.getByRole('button', { name });

    it('copies a summary of the chosen neighbor', async () => {
      const { user } = open(heard);
      await waitFor(() => expect(button('Copy summary')).toBeEnabled());

      await user.click(button('Copy summary'));

      expect(await navigator.clipboard.readText()).toBe(
        [
          'core-sw-01 (via LLDP and CDP)',
          'Port: GigabitEthernet1/0/12',
          'Management IP: 192.168.50.2',
          'Native VLAN: 50',
          'Voice VLAN: 150',
          'Platform: cisco WS-C2960X-48FPD-L',
          'Software: IOS 15.2(7)E8',
          'Capabilities: Switch, IGMP',
          'Duplex / speed: Full · 1 Gbps',
          'PoE: 15.4 W available (LLDP-MED)',
          'Location: Rack B3, 2nd floor',
          'MAC: 00:1b:54:aa:bb:8c',
        ].join('\n'),
      );
      expect(screen.getByRole('status')).toHaveTextContent('Summary copied.');
    });

    it('opens its web interface at its management address', async () => {
      const { window, user } = open(heard);
      await waitFor(() => expect(button('Open web UI')).toBeEnabled());

      await user.click(button('Open web UI'));

      expect(window.recordedDeviceOpens).toEqual([
        { kind: 'browser', address: '192.168.50.2', port: 80, secure: false },
      ]);
    });

    it('cannot open or ping a neighbor without a management address', async () => {
      const { user } = open(heard);
      await user.click(await screen.findByRole('button', { name: /SEP001122334455/ }));

      expect(button('Open web UI')).toBeDisabled();
      expect(button('Ping')).toBeDisabled();
      expect(button('Copy summary')).toBeEnabled();
    });

    it('pings it in the Ping tool', async () => {
      const { service, window, user } = open(heard);
      await waitFor(() => expect(button('Ping')).toBeEnabled());

      await user.click(button('Ping'));

      await waitFor(() =>
        expect(service.recordedRequests.find((r) => r.method === 'ping.add')?.params).toEqual({
          target: '192.168.50.2',
        }),
      );
      expect(window.recordedOpens).toEqual([{ tool: 'ping', size: 'large' }]);
    });

    it('exports every neighbor to CSV', async () => {
      const { window, user } = open(heard);
      await waitFor(() => expect(button('Export')).toBeEnabled());

      await user.click(button('Export'));

      const [saved] = window.recordedSaves;
      expect(saved.name).toMatch(/^neighbors-\d{4}-\d{2}-\d{2}-\d{4}\.csv$/);
      expect(saved.contents.split('\r\n')).toEqual([
        '﻿Name,Port,Port description,Management IP,Native VLAN,Voice VLAN,Platform,Software,Capabilities,Duplex / speed,PoE,Location,MAC,Heard by',
        'core-sw-01,Gi1/0/12,GigabitEthernet1/0/12,192.168.50.2,50,150,cisco WS-C2960X-48FPD-L,IOS 15.2(7)E8,"Switch, IGMP",Full · 1 Gbps,15.4 W available (LLDP-MED),"Rack B3, 2nd floor",00:1b:54:aa:bb:8c,LLDP and CDP',
        'SEP001122334455,Port 1,Port 1,,,,Cisco IP Phone 8841,IOS 15.2(7)E8,"Phone, Host",,,,00:11:22:33:44:55,CDP',
        '',
      ]);
      expect(await screen.findByRole('status')).toHaveTextContent(
        'Saved C:\\Users\\tech\\Documents\\saved.csv',
      );
    });

    it('has nothing to export before any neighbor is heard', async () => {
      open(idle);

      await waitFor(() => expect(button('Export')).toBeDisabled());
      expect(button('Copy summary')).toBeDisabled();
    });
  });

  it('only shows what is heard while the account is not approved', async () => {
    open(heard, 'not_approved');

    await waitFor(() => expect(screen.getByRole('button', { name: 'Listening' })).toBeDisabled());
    expect(screen.getByRole('button', { name: 'LLDP' })).toBeDisabled();
  });
});
