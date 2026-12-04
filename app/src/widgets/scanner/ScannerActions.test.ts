import { describe, expect, it } from 'vitest';
import { screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { FakeWidgetWindow } from '../../lib/window/fake-window';
import { renderWidgetWindow } from '../../test/render-widget';
import {
  SAVE_SETTINGS,
  STATE as DHCP_STATE,
  type DhcpSettings,
  type DhcpState,
} from '../dhcp/dhcp';
import { ADAPTERS, type Adapter } from '../ip-config/adapters';
import { ADD as PING_ADD, STATE as PING_STATE } from '../ping/ping';
import { tools } from '../registry';
import { WAKE } from '../wol/wol';
import { STATE, type Device, type ScanState } from './scanner';

const office: Adapter = {
  id: '{O}',
  name: 'Wi-Fi',
  description: 'Intel Wi-Fi',
  connected: true,
  speed_bps: null,
  mac: null,
  dhcp: true,
  addresses: [{ address: '192.168.1.37', prefix: 24 }],
  gateway: '192.168.1.1',
  dns: [],
  dns_automatic: true,
};

const pi: Device = {
  address: '192.168.1.104',
  mac: 'B8-27-EB-12-34-56',
  response_ms: 1.2,
  found_by: 'ping',
  open_ports: [22, 80, 443],
  hostname: 'raspberrypi',
  vendor: 'Raspberry Pi Foundation',
  web_title: 'Pi-hole',
  other_macs: [],
};

const done: ScanState = {
  running: false,
  settings: { target: '192.168.1.0/24', ports: [22, 80, 443], concurrency: 64 },
  progress: { checked: 254, total: 254, found: 1 },
  devices: [pi],
  unanswered: [],
  unanswered_capped: false,
  started_at: 1,
  finished_at: 2,
  stopped: false,
};

const dhcpSettings: DhcpSettings = {
  adapter_id: '{O}',
  pool_start: '192.168.1.100',
  pool_end: '192.168.1.200',
  prefix: 24,
  lease_seconds: 28_800,
  router: '192.168.1.1',
  dns: [],
  domain: null,
  wins: null,
  options: [],
  reservations: [{ mac: 'B8-27-EB-12-34-56', address: '192.168.1.150', name: null }],
  reserved_only: false,
  authoritative: false,
};

const dhcp: DhcpState = {
  running: false,
  settings: dhcpSettings,
  address: null,
  active_leases: 0,
  foreign_server: null,
  last_client: null,
};

function setup(devices: Device[] = [pi]) {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(ADAPTERS, { adapters: [office] });
  service.respond(STATE, { ...done, devices });
  const window = new FakeWidgetWindow();
  renderWidgetWindow(tools.scanner, 'large', { service, window });
  return { service, window };
}

async function choose(address = '192.168.1.104') {
  const row = await screen.findByText(address);
  await userEvent.click(row);
  return screen.getByRole('group', { name: `Actions for ${address}` });
}

describe('IP Scanner: device actions', () => {
  it('shows actions for the chosen device', async () => {
    setup();

    await choose();

    expect(screen.getByText('raspberrypi · 192.168.1.104')).toBeInTheDocument();
    for (const name of ['Browser', 'SSH', 'RDP', 'Ping', 'Wake', 'Reserve in DHCP']) {
      expect(screen.getByRole('button', { name })).toBeEnabled();
    }
  });

  it('opens the web page on the best web port, SSH and RDP', async () => {
    const { window } = setup();
    await choose();

    await userEvent.click(screen.getByRole('button', { name: 'Browser' }));
    await userEvent.click(screen.getByRole('button', { name: 'SSH' }));
    await userEvent.click(screen.getByRole('button', { name: 'RDP' }));

    await waitFor(() =>
      expect(window.recordedDeviceOpens).toEqual([
        { kind: 'browser', address: '192.168.1.104', port: 443, secure: true },
        { kind: 'ssh', address: '192.168.1.104' },
        { kind: 'rdp', address: '192.168.1.104' },
      ]),
    );
  });

  it('copies the IP and MAC', async () => {
    const user = userEvent.setup();
    setup();
    await user.click(await screen.findByText('192.168.1.104'));

    await user.click(screen.getByRole('button', { name: 'Copy IP and MAC' }));

    expect(await navigator.clipboard.readText()).toBe('192.168.1.104 B8-27-EB-12-34-56');
    expect(await screen.findByText('IP and MAC copied')).toBeInTheDocument();
  });

  it('pings it continuously in the Ping widget', async () => {
    const { service, window } = setup();
    service.respond(PING_STATE, { running: true, interval_ms: 1000, targets: [] });
    service.respond(PING_ADD, { running: true, interval_ms: 1000, targets: [] });
    await choose();

    await userEvent.click(screen.getByRole('button', { name: 'Ping' }));

    await waitFor(() =>
      expect(service.recordedRequests).toContainEqual({
        method: PING_ADD,
        params: { target: '192.168.1.104' },
      }),
    );
    await waitFor(() => expect(window.recordedOpens).toEqual([{ tool: 'ping', size: 'large' }]));
  });

  it('wakes it on its network’s broadcast address', async () => {
    const { service } = setup();
    service.respond(WAKE, { devices: [] });
    await choose();

    await userEvent.click(screen.getByRole('button', { name: 'Wake' }));

    expect(await screen.findByText('Magic packet sent to raspberrypi')).toBeInTheDocument();
    expect(service.recordedRequests).toContainEqual({
      method: WAKE,
      params: { mac: 'B8-27-EB-12-34-56', address: '192.168.1.255', port: 9 },
    });
  });

  it('reserves its address for its MAC in the DHCP Server', async () => {
    const { service } = setup();
    service.respond(DHCP_STATE, dhcp);
    service.respond(SAVE_SETTINGS, (settings: DhcpSettings) => ({ ...dhcp, settings }));
    await choose();

    await userEvent.click(screen.getByRole('button', { name: 'Reserve in DHCP' }));

    expect(
      await screen.findByText('192.168.1.104 is reserved for B8-27-EB-12-34-56 in the DHCP Server'),
    ).toBeInTheDocument();
    expect(service.recordedRequests).toContainEqual({
      method: SAVE_SETTINGS,
      params: {
        ...dhcpSettings,
        reservations: [{ mac: 'B8-27-EB-12-34-56', address: '192.168.1.104', name: 'raspberrypi' }],
      },
    });
  });

  it('says when the DHCP Server is not set up or refuses the reservation', async () => {
    const { service } = setup();
    service.respond(DHCP_STATE, { ...dhcp, settings: null });
    await choose();

    await userEvent.click(screen.getByRole('button', { name: 'Reserve in DHCP' }));
    expect(await screen.findByText(/Set up the DHCP Server first/)).toBeInTheDocument();

    service.respond(DHCP_STATE, dhcp);
    service.respond(SAVE_SETTINGS, () => {
      throw new ServiceError('invalid_settings', 'the reservation is outside the pool subnet');
    });
    await userEvent.click(screen.getByRole('button', { name: 'Reserve in DHCP' }));
    expect(
      await screen.findByText(
        'The DHCP Server can’t reserve it: the reservation is outside the pool subnet',
      ),
    ).toBeInTheDocument();
  });

  it('cannot wake or reserve a device whose MAC is unknown', async () => {
    setup([{ ...pi, mac: null }]);
    await choose();

    expect(screen.getByRole('button', { name: 'Wake' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Reserve in DHCP' })).toBeDisabled();
  });
});
