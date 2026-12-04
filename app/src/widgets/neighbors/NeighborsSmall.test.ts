import { afterEach, describe, expect, it, vi } from 'vitest';
import { screen } from '@testing-library/svelte';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import type { Adapter } from '../ip-config/adapters';
import { CHANGED, STATE, type Neighbor, type NeighborsState } from './neighbors';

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

const phone: Neighbor = {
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
  software: null,
  capabilities: ['Phone', 'Host'],
  full_duplex: null,
  speed_mbps: null,
  poe: null,
  location: null,
  protocols: ['cdp'],
  last_heard_ms: NOW - 5_000,
  expires_ms: NOW + 175_000,
};

const coreSwitch: Neighbor = {
  ...phone,
  id: '001b54aabb8c',
  mac: '00:1b:54:aa:bb:8c',
  name: 'core-sw-01',
  port: 'Gi1/0/12',
  port_description: 'GigabitEthernet1/0/12',
  management: ['192.168.50.2'],
  native_vlan: 50,
  platform: 'cisco WS-C2960X-48FPD-L',
  capabilities: ['Switch', 'IGMP'],
  protocols: ['cdp'],
  last_heard_ms: NOW - 12_000,
};

const listening: NeighborsState = {
  npcap: true,
  listening: true,
  adapter_id: ETHERNET,
  protocols: ['lldp', 'cdp', 'mndp', 'sonmp'],
  // A phone heard first: the switch is still the one shown.
  neighbors: [phone, coreSwitch],
  announce: false,
  error: null,
};

function open(state: NeighborsState = listening) {
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(NOW);
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(STATE, state);
  service.respond('ip_config.adapters', { adapters: [ethernet] });
  renderWidgetWindow(tools.neighbors, 'small', { service });
  return service;
}

afterEach(() => vi.useRealTimers());

describe('Neighbor Discovery: small widget', () => {
  it('shows the switch and port this PC is plugged into', async () => {
    open();

    expect(await screen.findByText('core-sw-01')).toBeInTheDocument();
    expect(screen.getByText('Gi1/0/12')).toBeInTheDocument();
    expect(await screen.findByText('Ethernet · via CDP')).toBeInTheDocument();
    expect(screen.getByText('VLAN 50')).toBeInTheDocument();
    expect(screen.getByText('12 s ago')).toBeInTheDocument();
    expect(screen.queryByText('SEP001122334455')).not.toBeInTheDocument();
  });

  it('updates live', async () => {
    const service = open();
    await screen.findByText('Gi1/0/12');

    service.emit(CHANGED, {
      ...listening,
      neighbors: [{ ...coreSwitch, port: 'Gi1/0/24', protocols: ['lldp', 'cdp'] }],
    });

    expect(await screen.findByText('Gi1/0/24')).toBeInTheDocument();
    expect(screen.getByText('Ethernet · via LLDP and CDP')).toBeInTheDocument();
  });

  it('says when it is waiting for the switch', async () => {
    open({ ...listening, neighbors: [] });

    expect(
      await screen.findByText('Waiting for the switch to announce itself…'),
    ).toBeInTheDocument();
    expect(screen.getByText('Ethernet · listening')).toBeInTheDocument();
  });

  it('says when it is not listening', async () => {
    open({ ...listening, listening: false, neighbors: [] });

    expect(await screen.findByText('Not listening')).toBeInTheDocument();
    expect(screen.getByText('Open the large widget to start listening.')).toBeInTheDocument();
  });

  it('is offered small and large', () => {
    expect(Object.keys(tools.neighbors.sizes)).toEqual(['small', 'large']);
  });
});
