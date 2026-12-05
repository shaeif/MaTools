import { describe, expect, it } from 'vitest';
import { screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { FakeWidgetWindow } from '../../lib/window/fake-window';
import { renderWidgetWindow } from '../../test/render-widget';
import { ADAPTERS, type Adapter } from '../ip-config/adapters';
import { tools } from '../registry';
import {
  CHANGED,
  askToShow,
  SAVE_SETTINGS,
  START,
  START_ANYWAY,
  STATE,
  STOP,
  LEASES,
  type DhcpSettings,
  type LeaseInfo,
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
  options: [{ code: 66, kind: 'text', value: '10.0.50.1' }],
  reservations: [],
  reserved_only: false,
  authoritative: false,
};

const fresh: DhcpState = {
  running: false,
  settings: null,
  address: null,
  active_leases: 0,
  foreign_server: null,
  last_client: null,
};

function serviceWith(state: DhcpState, leases: LeaseInfo[] = []) {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(ADAPTERS, { adapters: [wifi, lab] });
  service.respond(STATE, state);
  service.respond(LEASES, { leases });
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
        last_client: null,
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
        options: [],
        reservations: [],
        reserved_only: false,
        authoritative: false,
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
      last_client: null,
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
      last_client: null,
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
      last_client: null,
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
      last_client: null,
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
      last_client: null,
    };
    const service = serviceWith(running);
    open(service);
    expect(await screen.findByText('0 leases')).toBeInTheDocument();

    service.emit(CHANGED, {
      ...running,
      active_leases: 1,
      foreign_server: null,
      last_client: null,
    });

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

  it('says Internet Sharing is using the interface when it is', async () => {
    const service = serviceWith({ ...fresh, settings: savedLab });
    service.respond(START, () => {
      throw new ServiceError('paused_for_sharing');
    });
    open(service);
    await waitFor(() => expect(serverSwitch()).toBeEnabled());

    await userEvent.click(serverSwitch());

    expect(
      await screen.findByText(
        'Internet Sharing is on for this interface and hands out its addresses. Turn it off first.',
      ),
    ).toBeInTheDocument();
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
      last_client: null,
    });
    open(service);

    await userEvent.click(await screen.findByRole('button', { name: 'Start anyway' }));

    expect(service.recordedRequests).toContainEqual({ method: START_ANYWAY });
    expect(service.recordedRequests.map((r) => r.method)).not.toContain(START);
    await waitFor(() => expect(serverSwitch()).toHaveAttribute('aria-pressed', 'true'));
    expect(screen.queryByRole('button', { name: 'Start anyway' })).not.toBeInTheDocument();
    expect(screen.getByText('Serving 10.0.50.10 – 50')).toBeInTheDocument();
  });

  describe('Options tab', () => {
    async function openOptions(service: FakeServiceClient) {
      open(service);
      await waitFor(() => expect(field('Pool start').value).not.toBe(''));
      await userEvent.click(screen.getByRole('tab', { name: 'Options' }));
      return screen.getByRole('list', { name: 'Options sent' });
    }

    const rows = (list: HTMLElement) =>
      [...list.querySelectorAll('li')].map((li) => li.textContent?.replace(/\s+/g, ' ').trim());

    it('lists every option sent, with the Settings tab ones locked', async () => {
      const list = await openOptions(serviceWith({ ...fresh, settings: savedLab }));

      expect(rows(list)).toEqual([
        '1 Subnet mask 255.255.255.0',
        '3 Router 10.0.50.254',
        '6 DNS servers 10.0.50.1, 1.1.1.1',
        '15 Domain name lab.local',
        '51 Lease time 1d',
        '66 TFTP server name 10.0.50.1',
      ]);
      expect(within(list).getAllByLabelText('Set on the Settings tab')).toHaveLength(5);
      expect(within(list).getAllByRole('button')).toHaveLength(1);
      expect(within(list).getByRole('button', { name: 'Remove option 66' })).toBeInTheDocument();
    });

    it('adds an option from the common list and saves it', async () => {
      const service = serviceWith({ ...fresh, settings: savedLab });
      const list = await openOptions(service);

      await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Option to add' }), '67');
      await userEvent.type(screen.getByRole('textbox', { name: 'Value' }), 'pxelinux.0');
      await userEvent.click(screen.getByRole('button', { name: 'Add' }));
      await userEvent.click(screen.getByRole('button', { name: 'Save' }));

      expect(rows(list)).toContain('67 Boot file name pxelinux.0');
      expect(service.recordedRequests).toContainEqual({
        method: SAVE_SETTINGS,
        params: {
          ...savedLab,
          options: [
            { code: 66, kind: 'text', value: '10.0.50.1' },
            { code: 67, kind: 'text', value: 'pxelinux.0' },
          ],
        },
      });
    });

    it('adds a custom option by code with its value', async () => {
      const service = serviceWith({ ...fresh, settings: savedLab });
      const list = await openOptions(service);

      await userEvent.selectOptions(
        screen.getByRole('combobox', { name: 'Option to add' }),
        'other',
      );
      await userEvent.type(screen.getByRole('textbox', { name: 'Option code' }), '43');
      await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Value type' }), 'hex');
      await userEvent.type(screen.getByRole('textbox', { name: 'Value' }), '01 04 0a 00 32 01');
      await userEvent.click(screen.getByRole('button', { name: 'Add' }));
      await userEvent.click(screen.getByRole('button', { name: 'Save' }));

      expect(rows(list)).toContain('43 Option 43 01 04 0a 00 32 01');
      expect(service.recordedRequests).toContainEqual({
        method: SAVE_SETTINGS,
        params: {
          ...savedLab,
          options: [
            { code: 66, kind: 'text', value: '10.0.50.1' },
            { code: 43, kind: 'hex', value: '01 04 0a 00 32 01' },
          ],
        },
      });
    });

    it('explains options that cannot be added', async () => {
      const list = await openOptions(serviceWith({ ...fresh, settings: savedLab }));
      const add = () => userEvent.click(screen.getByRole('button', { name: 'Add' }));

      await userEvent.selectOptions(
        screen.getByRole('combobox', { name: 'Option to add' }),
        'other',
      );
      await userEvent.type(screen.getByRole('textbox', { name: 'Option code' }), '3');
      await userEvent.type(screen.getByRole('textbox', { name: 'Value' }), '10.0.50.1');
      await add();
      expect(
        screen.getByText('Option 3 is set on the Settings tab or by the server.'),
      ).toBeInTheDocument();

      await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Option to add' }), '42');
      await userEvent.clear(screen.getByRole('textbox', { name: 'Value' }));
      await userEvent.type(screen.getByRole('textbox', { name: 'Value' }), 'time.lab');
      await add();
      expect(
        screen.getByText('Type addresses like 192.168.50.1, separated by commas.'),
      ).toBeInTheDocument();

      await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Option to add' }), '66');
      await add();
      expect(screen.getByText('Option 66 is already added.')).toBeInTheDocument();
      expect(rows(list)).toHaveLength(6);
    });

    it('removes an added option', async () => {
      const service = serviceWith({ ...fresh, settings: savedLab });
      const list = await openOptions(service);

      await userEvent.click(within(list).getByRole('button', { name: 'Remove option 66' }));
      await userEvent.click(screen.getByRole('button', { name: 'Save' }));

      expect(rows(list)).not.toContain('66 TFTP server name 10.0.50.1');
      expect(service.recordedRequests).toContainEqual({
        method: SAVE_SETTINGS,
        params: { ...savedLab, options: [] },
      });
    });
  });

  describe('Leases tab', () => {
    const running: DhcpState = {
      running: true,
      settings: savedLab,
      address: '10.0.50.1',
      active_leases: 1,
      foreign_server: null,
      last_client: null,
    };
    const laptop = (partial: Partial<LeaseInfo> = {}): LeaseInfo => ({
      mac: '3C-7C-3F-11-22-33',
      address: '10.0.50.10',
      hostname: 'DESKTOP-7QK2',
      expires_at: Date.now() + (7 * 60 + 59) * 60_000 + 30_000,
      reserved: false,
      ...partial,
    });

    async function openLeases(service: FakeServiceClient) {
      open(service);
      await waitFor(() => expect(field('Pool start').value).toBe('10.0.50.10'));
      await userEvent.click(screen.getByRole('tab', { name: 'Leases' }));
    }

    const leaseRows = () =>
      [...screen.getByRole('list', { name: 'Leases' }).querySelectorAll('li')].map((li) =>
        li.textContent?.replace(/\s+/g, ' ').trim(),
      );
    const pin = (name: string) => screen.getByRole('button', { name });

    it('lists clients with hostname, MAC, address and time left', async () => {
      await openLeases(serviceWith(running, [laptop()]));

      await waitFor(() =>
        expect(leaseRows()).toEqual(['DESKTOP-7QK2 3C-7C-3F-11-22-33 10.0.50.10 7h 59m left']),
      );
      expect(pin('Reserve 10.0.50.10 for DESKTOP-7QK2')).toHaveAttribute('aria-pressed', 'false');
    });

    it('updates as clients get addresses', async () => {
      const service = serviceWith({ ...running, active_leases: 0 });
      await openLeases(service);
      expect(
        await screen.findByText('No clients yet. Leases show here as devices get addresses.'),
      ).toBeInTheDocument();

      service.respond(LEASES, { leases: [laptop({ hostname: null })] });
      service.emit(CHANGED, running);

      await waitFor(() =>
        expect(leaseRows()).toEqual(['Unnamed device 3C-7C-3F-11-22-33 10.0.50.10 7h 59m left']),
      );
    });

    it('reserves a lease so the device keeps its address', async () => {
      const service = serviceWith(running, [laptop()]);
      service.respond(SAVE_SETTINGS, (settings: DhcpSettings) => {
        service.respond(LEASES, { leases: [laptop({ reserved: true })] });
        return { ...running, settings };
      });
      await openLeases(service);

      await userEvent.click(await screen.findByRole('button', { name: /Reserve 10.0.50.10/ }));

      expect(service.recordedRequests).toContainEqual({
        method: SAVE_SETTINGS,
        params: {
          ...savedLab,
          reservations: [{ mac: '3C-7C-3F-11-22-33', address: '10.0.50.10', name: 'DESKTOP-7QK2' }],
        },
      });
      await waitFor(() =>
        expect(pin('Reserve 10.0.50.10 for DESKTOP-7QK2')).toHaveAttribute('aria-pressed', 'true'),
      );
    });

    it('shows reservations without a lease and removes them', async () => {
      const printer = { mac: '00-1B-A9-4C-5D-6E', address: '10.0.50.5', name: 'printer' };
      const service = serviceWith({
        ...running,
        settings: { ...savedLab, reservations: [printer] },
      });
      await openLeases(service);

      await waitFor(() =>
        expect(leaseRows()).toEqual(['printer 00-1B-A9-4C-5D-6E 10.0.50.5 Reserved, no lease now']),
      );
      await userEvent.click(pin('Reserve 10.0.50.5 for printer'));

      expect(service.recordedRequests).toContainEqual({
        method: SAVE_SETTINGS,
        params: { ...savedLab, reservations: [] },
      });
    });

    it('keeps unsaved settings when reserving', async () => {
      const service = serviceWith(running, [laptop()]);
      open(service);
      await waitFor(() => expect(field('Pool start').value).toBe('10.0.50.10'));
      await retype('Pool end', '10.0.50.60');
      await userEvent.click(screen.getByRole('tab', { name: 'Leases' }));

      await userEvent.click(await screen.findByRole('button', { name: /Reserve 10.0.50.10/ }));
      await userEvent.click(screen.getByRole('tab', { name: 'Settings' }));

      await waitFor(() => expect(screen.getByRole('button', { name: 'Save' })).toBeEnabled());
      expect(field('Pool end').value).toBe('10.0.50.60');
    });
  });

  it('saves reserved-only and authoritative modes', async () => {
    const service = serviceWith({ ...fresh, settings: savedLab });
    open(service);
    await waitFor(() => expect(field('Pool start').value).toBe('10.0.50.10'));

    await userEvent.click(screen.getByRole('checkbox', { name: 'Only serve reserved devices' }));
    await userEvent.click(
      screen.getByRole('checkbox', { name: 'Authoritative: refuse wrong or unknown requests' }),
    );
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));

    expect(service.recordedRequests).toContainEqual({
      method: SAVE_SETTINGS,
      params: { ...savedLab, reserved_only: true, authoritative: true },
    });
  });

  it('opens on the tab another widget asked for', async () => {
    askToShow('options');

    open(serviceWith({ ...fresh, settings: savedLab }));

    expect(screen.getByRole('tab', { name: 'Options' })).toHaveAttribute('aria-selected', 'true');
    expect(await screen.findByRole('list', { name: 'Options sent' })).toBeInTheDocument();
  });
});
