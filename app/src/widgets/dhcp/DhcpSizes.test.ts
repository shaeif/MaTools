import { describe, expect, it } from 'vitest';
import { screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { FakeWidgetWindow } from '../../lib/window/fake-window';
import { renderWidgetWindow } from '../../test/render-widget';
import { ADAPTERS, type Adapter } from '../ip-config/adapters';
import { tools } from '../registry';
import {
  CHANGED,
  START,
  START_ANYWAY,
  STATE,
  STOP,
  type DhcpSettings,
  type DhcpState,
  type LeaseInfo,
} from './dhcp';

const lab: Adapter = {
  id: '{L}',
  name: 'Lab',
  description: 'USB 2.5GbE',
  connected: true,
  speed_bps: 2_500_000_000,
  mac: null,
  dhcp: false,
  addresses: [{ address: '10.0.50.1', prefix: 24 }],
  gateway: null,
  dns: [],
  dns_automatic: false,
};

const settings: DhcpSettings = {
  adapter_id: '{L}',
  pool_start: '10.0.50.100',
  pool_end: '10.0.50.200',
  prefix: 24,
  lease_seconds: 28_800,
  router: '10.0.50.1',
  dns: [],
  domain: null,
  wins: null,
  options: [],
  reservations: [],
  reserved_only: false,
  authoritative: false,
};

const laptop: LeaseInfo = {
  mac: '3C-7C-3F-11-22-33',
  address: '10.0.50.100',
  hostname: 'DESKTOP-7QK2',
  expires_at: Date.now() + 3_600_000,
  reserved: false,
};

const stopped: DhcpState = {
  running: false,
  settings,
  address: null,
  active_leases: 0,
  foreign_server: null,
  last_client: null,
};

const running: DhcpState = {
  ...stopped,
  running: true,
  address: '10.0.50.1',
  active_leases: 3,
  last_client: laptop,
};

function serviceWith(state: DhcpState) {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(ADAPTERS, { adapters: [lab] });
  service.respond(STATE, state);
  return service;
}

const serverSwitch = () => screen.getByRole('button', { name: 'DHCP Server' });

describe('DHCP Server: medium widget', () => {
  function open(service: FakeServiceClient, window?: FakeWidgetWindow) {
    return renderWidgetWindow(tools.dhcp, 'medium', { service, window });
  }

  it('shows the interface, pool, lease count and last client', async () => {
    open(serviceWith(running));

    expect(await screen.findByText('Lab – 10.0.50.1')).toBeInTheDocument();
    expect(screen.getByText('Running')).toBeInTheDocument();
    expect(screen.getByText('10.0.50.100 – 200')).toBeInTheDocument();
    expect(
      screen.getByText('3 leases · last DESKTOP-7QK2 (10.0.50.100)', {
        normalizer: (s) => s.replace(/\s+/g, ' ').trim(),
      }),
    ).toBeInTheDocument();
    expect(serverSwitch()).toHaveAttribute('aria-pressed', 'true');
  });

  it('starts and stops the server', async () => {
    const service = serviceWith(stopped);
    service.respond(START, running);
    service.respond(STOP, stopped);
    open(service);
    await waitFor(() => expect(serverSwitch()).toBeEnabled());

    await userEvent.click(serverSwitch());
    await waitFor(() => expect(serverSwitch()).toHaveAttribute('aria-pressed', 'true'));
    await userEvent.click(serverSwitch());

    expect(service.recordedRequests.map((r) => r.method)).toEqual(
      expect.arrayContaining([START, STOP]),
    );
    await waitFor(() => expect(serverSwitch()).toHaveAttribute('aria-pressed', 'false'));
  });

  it('stays in step when the large widget starts the server', async () => {
    const service = serviceWith(stopped);
    open(service);
    await waitFor(() => expect(serverSwitch()).toHaveAttribute('aria-pressed', 'false'));

    service.emit(CHANGED, running);

    await waitFor(() => expect(serverSwitch()).toHaveAttribute('aria-pressed', 'true'));
    expect(screen.getByText('Running')).toBeInTheDocument();
  });

  it('updates the lease count and last client live', async () => {
    const service = serviceWith({ ...running, active_leases: 0, last_client: null });
    open(service);
    expect(await screen.findByText('0 leases')).toBeInTheDocument();

    service.emit(CHANGED, {
      ...running,
      active_leases: 1,
      last_client: { ...laptop, hostname: null },
    });

    expect(
      await screen.findByText('1 lease · last 3C-7C-3F-11-22-33 (10.0.50.100)', {
        normalizer: (s) => s.replace(/\s+/g, ' ').trim(),
      }),
    ).toBeInTheDocument();
  });

  it('names a Foreign DHCP server and starts anyway when asked', async () => {
    const service = serviceWith({ ...stopped, foreign_server: '10.0.50.254' });
    service.respond(START_ANYWAY, running);
    open(service);

    expect(await screen.findByText('Another DHCP server answers: 10.0.50.254')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Start anyway' }));

    expect(service.recordedRequests).toContainEqual({ method: START_ANYWAY });
    await waitFor(() => expect(serverSwitch()).toHaveAttribute('aria-pressed', 'true'));
  });

  it('asks for the settings when nothing is set up, and opens them', async () => {
    const window = new FakeWidgetWindow();
    open(serviceWith({ ...stopped, settings: null }), window);

    expect(
      await screen.findByText('Not set up yet. Open the settings to choose an interface and pool.'),
    ).toBeInTheDocument();
    expect(serverSwitch()).toBeDisabled();

    await userEvent.click(screen.getByRole('button', { name: 'Open DHCP Server settings' }));

    expect(window.recordedSizes).toEqual(['large']);
  });
});

describe('DHCP Server: small widget', () => {
  it('shows whether it runs and the lease count, live', async () => {
    const service = serviceWith(running);
    renderWidgetWindow(tools.dhcp, 'small', { service });

    expect(await screen.findByText('Running')).toBeInTheDocument();
    expect(screen.getByText('3')).toBeInTheDocument();
    expect(screen.getByText('leases')).toBeInTheDocument();

    service.emit(CHANGED, { ...running, active_leases: 1 });

    expect(await screen.findByText('1')).toBeInTheDocument();
    expect(screen.getByText('lease')).toBeInTheDocument();
  });

  it('shows when it is stopped', async () => {
    renderWidgetWindow(tools.dhcp, 'small', { service: serviceWith(stopped) });

    expect(await screen.findByText('Stopped')).toBeInTheDocument();
    expect(screen.getByText('0')).toBeInTheDocument();
  });
});
