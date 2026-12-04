import { describe, expect, it } from 'vitest';
import { screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import { PING, PING_CHANGED, SET_PING, type PingSettings } from '../toolbox/ping';
import {
  CHANGED,
  CLOSE_PORT,
  OPEN_PORT,
  SET_GROUP,
  STATE,
  type FirewallState,
  type OpenPort,
} from './firewall';

const ping: PingSettings = {
  allowed: true,
  profiles: { domain: true, private: true, public: false },
  ipv6: true,
};

const state: FirewallState = {
  groups: [
    { group: 'remote_desktop', enabled: false },
    { group: 'file_sharing', enabled: true },
    { group: 'network_discovery', enabled: true },
  ],
  open_ports: [{ protocol: 'udp', port: 514, name: 'Syslog' }],
};

function connected() {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(PING, ping);
  service.respond(STATE, state);
  return service;
}

function open(service: FakeServiceClient) {
  return renderWidgetWindow(tools.quick, 'large', { service });
}

const requests = (service: FakeServiceClient, method: string) =>
  service.recordedRequests.filter((r) => r.method === method).map((r) => r.params);

const chips = () =>
  [...screen.getByRole('list', { name: 'Ports opened with MaTools' }).querySelectorAll('li')].map(
    (li) => li.textContent?.trim(),
  );

describe('Quick Actions: firewall', () => {
  it('shows each switch as the firewall has it', async () => {
    open(connected());

    const remote = await screen.findByRole('button', { name: 'Remote Desktop' });
    expect(remote).toHaveAttribute('aria-pressed', 'false');
    expect(screen.getByRole('button', { name: 'File and printer sharing' })).toHaveAttribute(
      'aria-pressed',
      'true',
    );
    expect(screen.getByRole('button', { name: 'Network discovery' })).toHaveAttribute(
      'aria-pressed',
      'true',
    );
    const allowPing = screen.getByRole('button', { name: 'Allow ping' });
    expect(allowPing).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByText('Domain, Private · IPv4 + IPv6')).toBeInTheDocument();
  });

  it('switches a group and shows the result', async () => {
    const service = connected();
    service.respond(SET_GROUP, {
      ...state,
      groups: [{ group: 'remote_desktop', enabled: true }, ...state.groups.slice(1)],
    });
    open(service);

    await userEvent.click(await screen.findByRole('button', { name: 'Remote Desktop' }));

    expect(requests(service, SET_GROUP)).toEqual([{ group: 'remote_desktop', enabled: true }]);
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Remote Desktop' })).toHaveAttribute(
        'aria-pressed',
        'true',
      ),
    );
  });

  it('switches Allow ping through the same setting as the Toolbox, keeping its profiles', async () => {
    const service = connected();
    service.respond(SET_PING, (settings: PingSettings) => settings);
    open(service);

    await userEvent.click(await screen.findByRole('button', { name: 'Allow ping' }));

    expect(requests(service, SET_PING)).toEqual([{ ...ping, allowed: false }]);
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Allow ping' })).toHaveAttribute(
        'aria-pressed',
        'false',
      ),
    );
  });

  it('follows changes made elsewhere, like the Toolbox switch', async () => {
    const service = connected();
    open(service);
    await screen.findByRole('button', { name: 'Allow ping' });

    service.emit(PING_CHANGED, { ...ping, allowed: false });
    service.emit(CHANGED, { ...state, open_ports: [] });

    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Allow ping' })).toHaveAttribute(
        'aria-pressed',
        'false',
      ),
    );
    expect(screen.queryByRole('list', { name: 'Ports opened with MaTools' })).toBeNull();
  });

  it('opens a named port and lists it', async () => {
    const service = connected();
    service.respond(OPEN_PORT, (port: OpenPort) => ({
      ...state,
      open_ports: [port, ...state.open_ports],
    }));
    open(service);
    await waitFor(() => expect(chips()).toEqual(['UDP 514 · Syslog']));

    await userEvent.type(screen.getByRole('textbox', { name: 'Open a port' }), '8080');
    await userEvent.type(screen.getByRole('textbox', { name: 'Name' }), 'Web test');
    await userEvent.click(screen.getByRole('button', { name: 'Open' }));

    expect(requests(service, OPEN_PORT)).toEqual([
      { protocol: 'tcp', port: 8080, name: 'Web test' },
    ]);
    await waitFor(() => expect(chips()).toEqual(['TCP 8080 · Web test', 'UDP 514 · Syslog']));
    expect(screen.getByRole('textbox', { name: 'Open a port' })).toHaveValue('');
  });

  it('opens a UDP port', async () => {
    const service = connected();
    service.respond(OPEN_PORT, state);
    open(service);

    await userEvent.type(await screen.findByRole('textbox', { name: 'Open a port' }), '69');
    await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Protocol' }), 'UDP');
    await userEvent.click(screen.getByRole('button', { name: 'Open' }));

    expect(requests(service, OPEN_PORT)).toEqual([{ protocol: 'udp', port: 69, name: '' }]);
  });

  it('does not open a port that is not 1 to 65535', async () => {
    open(connected());

    await userEvent.type(await screen.findByRole('textbox', { name: 'Open a port' }), '70000');

    expect(screen.getByRole('button', { name: 'Open' })).toBeDisabled();
  });

  it('closes an opened port from its chip', async () => {
    const service = connected();
    service.respond(CLOSE_PORT, { ...state, open_ports: [] });
    open(service);

    const list = await screen.findByRole('list', { name: 'Ports opened with MaTools' });
    await userEvent.click(within(list).getByRole('button', { name: 'Close UDP 514' }));

    expect(requests(service, CLOSE_PORT)).toEqual([{ protocol: 'udp', port: 514 }]);
    await waitFor(() =>
      expect(screen.queryByRole('list', { name: 'Ports opened with MaTools' })).toBeNull(),
    );
  });

  it('says when the firewall refuses a change', async () => {
    const service = connected();
    service.respond(SET_GROUP, () => {
      throw new ServiceError('firewall_failed', 'access denied');
    });
    open(service);

    await userEvent.click(await screen.findByRole('button', { name: 'Network discovery' }));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Windows Firewall did not make the change.',
    );
  });
});
