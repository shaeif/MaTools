import { describe, expect, it } from 'vitest';
import { screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { FakeWidgetWindow } from '../../lib/window/fake-window';
import { renderWidgetWindow } from '../../test/render-widget';
import { ADAPTERS, type Adapter } from '../ip-config/adapters';
import { tools } from '../registry';
import {
  CHANGED,
  SAVE_SETTINGS,
  START,
  START_ANYWAY,
  STATE,
  STOP,
  type DhcpSettings,
  type DhcpState,
} from './dhcp';

const wifi: Adapter = {
  id: '{W}',
  name: 'Wi-Fi',
  description: 'Intel(R) Wi-Fi 6 AX201',
  connected: true,
  speed_bps: 866_000_000,
  mac: null,
  dhcp: true,
  addresses: [{ address: '192.168.1.12', prefix: 24 }],
  gateway: '192.168.1.1',
  dns: ['192.168.1.1'],
  dns_automatic: true,
};

const lab: Adapter = {
  ...wifi,
  id: '{L}',
  name: 'Lab',
  description: 'USB 2.5GbE',
  dhcp: false,
  addresses: [{ address: '10.0.50.1', prefix: 24 }],
  gateway: null,
  dns: ['1.1.1.1'],
  dns_automatic: false,
};

const savedLab: DhcpSettings = {
  adapter_id: '{L}',
  pool_start: '10.0.50.10',
  pool_end: '10.0.50.50',
  prefix: 24,
  lease_seconds: 86_400,
  router: '10.0.50.254',
  dns: ['10.0.50.1', '1.1.1.1'],
  domain: 'lab.local',
  wins: null,
};

const fresh: DhcpState = {
  running: false,
  settings: null,
  address: null,
  active_leases: 0,
  foreign_server: null,
};

function serviceWith(state: DhcpState) {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(ADAPTERS, { adapters: [wifi, lab] });
  service.respond(STATE, state);
  service.respond(SAVE_SETTINGS, (settings: DhcpSettings) => ({ ...state, settings }));
  return service;
}

function open(service: FakeServiceClient, window?: FakeWidgetWindow) {
  return renderWidgetWindow(tools.dhcp, 'large', { service, window });
}

const field = (label: string) => screen.getByLabelText(label) as HTMLInputElement;
const serverSwitch = () => screen.getByRole('button', { name: 'DHCP Server' });
const interfacePicker = () =>
  screen.getByRole('combobox', { name: 'Serve on interface' }) as HTMLSelectElement;

async function retype(label: string, value: string) {
  await userEvent.clear(field(label));
  if (value !== '') await userEvent.type(field(label), value);
}

describe('DHCP Server', () => {
  it('is a widget titled DHCP Server', () => {
    open(serviceWith(fresh));

    expect(screen.getByRole('region', { name: 'DHCP Server widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'DHCP Server' })).toBeInTheDocument();
  });

  it('suggests a pool on the static interface before anything is saved', async () => {
    open(serviceWith(fresh));

    await waitFor(() => expect(interfacePicker().value).toBe('{L}'));
    expect(field('Pool start').value).toBe('10.0.50.100');
    expect(field('Pool end').value).toBe('10.0.50.200');
    expect(field('Subnet mask').value).toBe('255.255.255.0');
    expect(field('Lease time').value).toBe('8h');
    expect(field('Router (option 3)').value).toBe('10.0.50.1');
    expect(field('DNS servers (option 6)').value).toBe('1.1.1.1');
    expect(field('Domain name (option 15)').value).toBe('');
    expect(screen.getByRole('option', { name: 'Wi-Fi – 192.168.1.12 (DHCP)' })).toBeInTheDocument();
    expect(screen.getByRole('option', { name: 'Lab – 10.0.50.1' })).toBeInTheDocument();
  });

  it('shows the saved settings and what the running server is doing', async () => {
    open(
      serviceWith({
        running: true,
        settings: savedLab,
        address: '10.0.50.1',
        active_leases: 3,
        foreign_server: null,
      }),
    );

    expect(await screen.findByText('Serving 10.0.50.10 – 50')).toBeInTheDocument();
    expect(screen.getByText('3 leases')).toBeInTheDocument();
    expect(field('Pool start').value).toBe('10.0.50.10');
    expect(field('Lease time').value).toBe('1d');
    expect(field('Router (option 3)').value).toBe('10.0.50.254');
    expect(field('DNS servers (option 6)').value).toBe('10.0.50.1, 1.1.1.1');
    expect(field('Domain name (option 15)').value).toBe('lab.local');
    expect(serverSwitch()).toHaveAttribute('aria-pressed', 'true');
  });

  it('won’t serve on an interface that gets its own address from DHCP, and offers to set an IP', async () => {
    const window = new FakeWidgetWindow();
    open(serviceWith(fresh), window);
    await waitFor(() => expect(interfacePicker().value).toBe('{L}'));

    await userEvent.selectOptions(interfacePicker(), '{W}');

    expect(
      screen.getByText('This interface gets its IP from DHCP. Give it a static IP first.'),
    ).toBeInTheDocument();
    expect(serverSwitch()).toBeDisabled();
    expect(field('Pool start').value).toBe('192.168.1.100');

    await userEvent.click(screen.getByRole('button', { name: 'Set IP' }));

    expect(window.recordedOpens).toEqual([{ tool: 'ip-config', size: 'large' }]);
  });

  it('saves the settings as typed', async () => {
    const service = serviceWith(fresh);
    open(service);
    await waitFor(() => expect(field('Pool start').value).toBe('10.0.50.100'));

    await retype('Pool end', '10.0.50.150');
    await retype('Lease time', '1d 12h');
    await retype('Domain name (option 15)', 'lab.local');
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));

    expect(service.recordedRequests).toContainEqual({
      method: SAVE_SETTINGS,
      params: {
        adapter_id: '{L}',
        pool_start: '10.0.50.100',
        pool_end: '10.0.50.150',
        prefix: 24,
        lease_seconds: 129_600,
        router: '10.0.50.1',
        dns: ['1.1.1.1'],
        domain: 'lab.local',
        wins: null,
      },
    });
    expect(await screen.findByRole('status')).toHaveTextContent('Saved');
  });

  it('says the running server picked up the new settings', async () => {
    const service = serviceWith({
      running: true,
      settings: savedLab,
      address: '10.0.50.1',
      active_leases: 0,
      foreign_server: null,
    });
    open(service);
    await waitFor(() => expect(field('Pool start').value).toBe('10.0.50.10'));

    await retype('Router (option 3)', '');
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));

    expect(service.recordedRequests).toContainEqual({
      method: SAVE_SETTINGS,
      params: { ...savedLab, router: null },
    });
    expect(await screen.findByRole('status')).toHaveTextContent('Saved, server reloaded');
  });

  it('explains what is wrong with the form instead of saving it', async () => {
    const service = serviceWith(fresh);
    open(service);
    await waitFor(() => expect(field('Pool start').value).toBe('10.0.50.100'));

    await retype('Lease time', 'forever');
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));

    expect(await screen.findByText('Type the lease time like 8h, 1d or 30m.')).toBeInTheDocument();
    expect(service.recordedRequests.map((r) => r.method)).not.toContain(SAVE_SETTINGS);
  });

  it('explains settings the service refuses', async () => {
    const service = serviceWith(fresh);
    service.respond(SAVE_SETTINGS, () => {
      throw new ServiceError('invalid_settings');
    });
    open(service);
    await waitFor(() => expect(field('Pool start').value).toBe('10.0.50.100'));

    await userEvent.click(screen.getByRole('button', { name: 'Save' }));

    expect(
      await screen.findByText('These settings can’t work. Check the pool, mask and addresses.'),
    ).toBeInTheDocument();
  });

  it('reverts the form to what is saved', async () => {
    open(serviceWith({ ...fresh, settings: savedLab }));
    await waitFor(() => expect(field('Pool start').value).toBe('10.0.50.10'));
    const revert = screen.getByRole('button', { name: 'Revert' });
    expect(revert).toBeDisabled();

    await retype('Pool start', '10.0.50.20');
    await userEvent.click(revert);

    expect(field('Pool start').value).toBe('10.0.50.10');
    expect(revert).toBeDisabled();
  });

  it('saves the form and then starts the server', async () => {
    const service = serviceWith(fresh);
    service.respond(START, () => ({
      running: true,
      settings: { ...savedLab, pool_start: '10.0.50.100', pool_end: '10.0.50.200' },
      address: '10.0.50.1',
      active_leases: 0,
      foreign_server: null,
    }));
    open(service);
    await waitFor(() => expect(serverSwitch()).toBeEnabled());

    await userEvent.click(serverSwitch());

    const methods = service.recordedRequests.map((r) => r.method);
    expect(methods.indexOf(SAVE_SETTINGS)).toBeGreaterThan(-1);
    expect(methods.indexOf(START)).toBeGreaterThan(methods.indexOf(SAVE_SETTINGS));
    expect(await screen.findByText('Serving 10.0.50.100 – 200')).toBeInTheDocument();
    expect(serverSwitch()).toHaveAttribute('aria-pressed', 'true');
  });

  it('starts saved settings without saving them again', async () => {
    const service = serviceWith({ ...fresh, settings: savedLab });
    service.respond(START, {
      running: true,
      settings: savedLab,
      address: '10.0.50.1',
      active_leases: 0,
      foreign_server: null,
    });
    open(service);
    await waitFor(() => expect(serverSwitch()).toBeEnabled());

    await userEvent.click(serverSwitch());

    const methods = service.recordedRequests.map((r) => r.method);
    expect(methods).toContain(START);
    expect(methods).not.toContain(SAVE_SETTINGS);
  });

  it('stops the server', async () => {
    const service = serviceWith({
      running: true,
      settings: savedLab,
      address: '10.0.50.1',
      active_leases: 2,
      foreign_server: null,
    });
    service.respond(STOP, { ...fresh, settings: savedLab });
    open(service);
    await waitFor(() => expect(serverSwitch()).toHaveAttribute('aria-pressed', 'true'));

    await userEvent.click(serverSwitch());

    expect(service.recordedRequests).toContainEqual({ method: STOP });
    await waitFor(() => expect(serverSwitch()).toHaveAttribute('aria-pressed', 'false'));
  });

  it('counts leases as clients get them', async () => {
    const running: DhcpState = {
      running: true,
      settings: savedLab,
      address: '10.0.50.1',
      active_leases: 0,
      foreign_server: null,
    };
    const service = serviceWith(running);
    open(service);
    expect(await screen.findByText('0 leases')).toBeInTheDocument();

    service.emit(CHANGED, { ...running, active_leases: 1, foreign_server: null });

    expect(await screen.findByText('1 lease')).toBeInTheDocument();
  });

  it('explains why the server could not start', async () => {
    const service = serviceWith({ ...fresh, settings: savedLab });
    service.respond(START, () => {
      throw new ServiceError('port_in_use');
    });
    open(service);
    await waitFor(() => expect(serverSwitch()).toBeEnabled());

    await userEvent.click(serverSwitch());

    expect(
      await screen.findByText(
        'Another program is using UDP 67 (a DHCP server or Internet Sharing).',
      ),
    ).toBeInTheDocument();
    expect(serverSwitch()).toHaveAttribute('aria-pressed', 'false');
  });

  it('checks for another DHCP server first and names it instead of starting', async () => {
    const service = serviceWith({ ...fresh, settings: savedLab });
    let answer: (state: DhcpState) => void = () => {};
    service.respond(START, () => new Promise<DhcpState>((resolve) => (answer = resolve)));
    open(service);
    await waitFor(() => expect(serverSwitch()).toBeEnabled());

    await userEvent.click(serverSwitch());
    expect(await screen.findByText('Checking for other DHCP servers…')).toBeInTheDocument();
    answer({ ...fresh, settings: savedLab, foreign_server: '10.0.50.254' });

    expect(
      await screen.findByText(
        'Another DHCP server (10.0.50.254) answers on this network. Starting this one could hand out clashing addresses.',
      ),
    ).toBeInTheDocument();
    expect(serverSwitch()).toHaveAttribute('aria-pressed', 'false');
  });

  it('starts anyway when asked', async () => {
    const service = serviceWith({ ...fresh, settings: savedLab, foreign_server: '10.0.50.254' });
    service.respond(START_ANYWAY, {
      running: true,
      settings: savedLab,
      address: '10.0.50.1',
      active_leases: 0,
      foreign_server: null,
    });
    open(service);

    await userEvent.click(await screen.findByRole('button', { name: 'Start anyway' }));

    expect(service.recordedRequests).toContainEqual({ method: START_ANYWAY });
    expect(service.recordedRequests.map((r) => r.method)).not.toContain(START);
    await waitFor(() => expect(serverSwitch()).toHaveAttribute('aria-pressed', 'true'));
    expect(screen.queryByRole('button', { name: 'Start anyway' })).not.toBeInTheDocument();
    expect(screen.getByText('Serving 10.0.50.10 – 50')).toBeInTheDocument();
  });
});
