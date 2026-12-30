import { describe, expect, it } from 'vitest';
import { screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import type { Adapter } from '../ip-config/adapters';
import { CHANGED, START, STATE, STOP, type SharingState } from './sharing';

const WIFI = '{wifi}';
const LAB = '{lab}';

function adapter(id: string, name: string, address: string, gateway: string | null): Adapter {
  return {
    id,
    name,
    description: '',
    connected: true,
    speed_bps: 1e9,
    mac: null,
    dhcp: gateway !== null,
    addresses: [{ address, prefix: 24 }],
    gateway,
    dns: [],
    dns_automatic: false,
  };
}

const adapters = [
  adapter(WIFI, 'Wi-Fi', '10.0.0.42', '10.0.0.1'),
  adapter(LAB, 'Ethernet 2', '192.168.50.1', null),
];

const off: SharingState = {
  on: false,
  from: null,
  to: null,
  address: null,
  devices: 0,
  dhcp_paused: false,
};

const on: SharingState = {
  on: true,
  from: WIFI,
  to: LAB,
  address: '192.168.137.1',
  devices: 3,
  dhcp_paused: true,
};

function open(state: SharingState = off, dhcpOn = LAB, inApp = false) {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0', inApp });
  service.respond(STATE, state);
  service.respond('ip_config.adapters', { adapters });
  service.respond('dhcp.state', {
    running: !state.on,
    settings: { adapter_id: dhcpOn },
    address: null,
    active_leases: 0,
    foreign_server: null,
    last_client: null,
  });
  service.respond(START, on);
  service.respond(STOP, off);
  const rendered = renderWidgetWindow(tools.sharing, 'large', { service });
  return { service, window: rendered.window, user: userEvent.setup() };
}

describe('Internet Sharing', () => {
  it('is a widget titled Internet Sharing', () => {
    open();

    expect(screen.getByRole('region', { name: 'Internet Sharing widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Internet Sharing' })).toBeInTheDocument();
  });

  it('suggests sharing the adapter with internet to another one', async () => {
    open();

    await waitFor(() =>
      expect(screen.getByLabelText('Share internet from')).toHaveDisplayValue('Wi-Fi – 10.0.0.42'),
    );
    expect(screen.getByLabelText('To devices on')).toHaveDisplayValue('Ethernet 2 – 192.168.50.1');
  });

  it('turns sharing on between the chosen adapters', async () => {
    const { service, user } = open();
    await waitFor(() => expect(screen.getByRole('button', { name: 'Turn on' })).toBeEnabled());

    await user.click(screen.getByRole('button', { name: 'Turn on' }));

    expect(service.recordedRequests.find((r) => r.method === START)?.params).toEqual({
      from: WIFI,
      to: LAB,
    });
    expect(await screen.findByText('Sharing · 3 devices online')).toBeInTheDocument();
    expect(screen.getByText('192.168.137.1')).toBeInTheDocument();
    expect(screen.getByLabelText('Share internet from')).toBeDisabled();
  });

  it('turns sharing off', async () => {
    const { service, user } = open(on);
    await user.click(await screen.findByRole('button', { name: 'Turn off' }));

    expect(service.recordedRequests.some((r) => r.method === STOP)).toBe(true);
    expect(await screen.findByText('Not sharing')).toBeInTheDocument();
  });

  it('explains what Windows does, and that the DHCP Server there pauses', async () => {
    open();

    const note = await screen.findByRole('note');
    await waitFor(() =>
      expect(note).toHaveTextContent(
        'Windows sets Ethernet 2 to 192.168.50.1 and runs its own DHCP. Your DHCP Server on Ethernet 2 is paused while sharing is on.',
      ),
    );
  });

  it("says an adapter on DHCP gets Windows' own address", async () => {
    const { user } = open(off, '{elsewhere}');
    await screen.findByRole('note');

    await user.selectOptions(screen.getByLabelText('To devices on'), LAB);
    await user.selectOptions(screen.getByLabelText('Share internet from'), LAB);
    await user.selectOptions(screen.getByLabelText('To devices on'), WIFI);

    expect(screen.getByRole('note')).toHaveTextContent('Windows sets Wi-Fi to 192.168.137.1');
  });

  it('does not mention the DHCP Server when it serves another adapter', async () => {
    open(off, '{elsewhere}');

    const note = await screen.findByRole('note');
    await waitFor(() => expect(note).toHaveTextContent('Windows sets Ethernet 2 to 192.168.50.1'));
    expect(note).not.toHaveTextContent('DHCP Server');
  });

  it('follows sharing changed elsewhere', async () => {
    const { service } = open();
    await screen.findByText('Not sharing');

    service.emit(CHANGED, { ...on, devices: 1 });

    expect(await screen.findByText('Sharing · 1 device online')).toBeInTheDocument();
  });

  it('says why sharing could not be turned on', async () => {
    const { service, user } = open();
    service.respond(START, () => {
      throw new ServiceError('sharing_failed', 'no');
    });
    await waitFor(() => expect(screen.getByRole('button', { name: 'Turn on' })).toBeEnabled());

    await user.click(screen.getByRole('button', { name: 'Turn on' }));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Windows could not change Internet Sharing.',
    );
  });

  it('says when Windows refuses to tell', async () => {
    const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
    service.respond(STATE, () => {
      throw new ServiceError('not_allowed', 'Access is denied.');
    });
    renderWidgetWindow(tools.sharing, 'large', { service });

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Windows refused: Internet Sharing needs administrator rights.',
    );
  });

  it('opens the DHCP Server', async () => {
    const { window, user } = open();

    await user.click(screen.getByRole('button', { name: 'DHCP Server' }));

    expect(window.recordedOpens).toEqual([{ tool: 'dhcp', size: 'large' }]);
  });

  it('says to turn it off before uninstalling, only without the service', async () => {
    const hint = /Turn it off before you uninstall MaTools/;
    const first = open(on, LAB, true);
    expect(await screen.findByText(hint)).toBeInTheDocument();
    await first.user.click(screen.getByRole('button', { name: 'Turn off' }));
    await waitFor(() => expect(screen.queryByText(hint)).toBeNull());
  });

  it('has no such hint with the service', async () => {
    open(on);
    await screen.findByRole('button', { name: 'Turn off' });
    expect(screen.queryByText(/before you uninstall/)).toBeNull();
  });

  it('says when the permission was not given', async () => {
    const { service, user } = open(off, LAB, true);
    service.respond(START, () => {
      throw new ServiceError('permission_declined');
    });
    await user.click(await screen.findByRole('button', { name: 'Turn on' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('permission');
  });
});
