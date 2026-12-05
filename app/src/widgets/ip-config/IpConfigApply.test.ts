import { describe, expect, it } from 'vitest';
import { screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import { ADAPTERS, APPLY, CHECK_ADDRESS, RENEW, type Adapter } from './adapters';

const ethernet: Adapter = {
  id: '{E}',
  name: 'Ethernet',
  description: 'Intel(R) Ethernet Connection I219-V',
  connected: true,
  speed_bps: 1_000_000_000,
  mac: '8C-16-45-12-34-56',
  dhcp: true,
  addresses: [{ address: '192.168.1.23', prefix: 24 }],
  gateway: '192.168.1.1',
  dns: ['192.168.1.1'],
  dns_automatic: true,
};

const usb: Adapter = {
  id: '{U}',
  name: 'Ethernet 2',
  description: 'USB 2.5GbE',
  connected: false,
  speed_bps: null,
  mac: null,
  dhcp: false,
  addresses: [{ address: '172.16.5.10', prefix: 16 }],
  gateway: '172.16.0.1',
  dns: ['1.1.1.1'],
  dns_automatic: false,
};

function serviceWith(adapters: Adapter[] = [ethernet, usb]) {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(ADAPTERS, { adapters });
  service.respond(CHECK_ADDRESS, { result: 'free' });
  service.respond(APPLY, { adapters });
  service.respond(RENEW, { adapters });
  return service;
}

async function open(service = serviceWith()) {
  renderWidgetWindow(tools['ip-config'], 'large', { service });
  await screen.findByText('Connected · 1 Gbps');
  return service;
}

const field = (name: string) => screen.getByRole('textbox', { name }) as HTMLInputElement;
const button = (name: string) => screen.getByRole('button', { name });
const applies = (service: FakeServiceClient) =>
  service.recordedRequests.filter((r) => r.method === APPLY);

async function retype(name: string, value: string) {
  await userEvent.clear(field(name));
  if (value) await userEvent.type(field(name), value);
}

describe('IP Config: changing address settings', () => {
  it('sets a fixed address after an inline confirmation', async () => {
    const service = await open();

    await userEvent.click(button('Static IP'));
    await retype('IP address', '192.168.10.50');
    await retype('Subnet mask or prefix', '24');
    await retype('Gateway', '192.168.10.1');
    await retype('Preferred DNS', '192.168.10.2');
    await retype('Alternate DNS', '1.1.1.1');
    await userEvent.click(button('Apply'));

    expect(
      await screen.findByText('Set Ethernet to 192.168.10.50/24 via 192.168.10.1?'),
    ).toBeInTheDocument();
    expect(applies(service)).toEqual([]);

    await userEvent.click(button('Confirm'));

    expect(await screen.findByText('Applied')).toBeInTheDocument();
    expect(applies(service)).toEqual([
      {
        method: APPLY,
        params: {
          adapter_id: '{E}',
          address: {
            mode: 'static',
            address: '192.168.10.50',
            prefix: 24,
            gateway: '192.168.10.1',
          },
          dns: ['192.168.10.2', '1.1.1.1'],
        },
      },
    ]);
  });

  it('switches a fixed adapter to DHCP with automatic DNS', async () => {
    const service = await open();
    await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Network adapter' }), '{U}');

    await userEvent.click(button('DHCP (automatic)'));
    await userEvent.click(button('Apply'));
    expect(await screen.findByText('Switch Ethernet 2 to DHCP?')).toBeInTheDocument();
    await userEvent.click(button('Confirm'));

    await screen.findByText('Applied');
    expect(applies(service)[0].params).toEqual({
      adapter_id: '{U}',
      address: { mode: 'dhcp' },
      dns: null,
    });
  });

  it('keeps DHCP but types in the DNS servers', async () => {
    const service = await open();

    await userEvent.click(screen.getByRole('button', { name: 'DNS' }));
    await retype('Preferred DNS', '9.9.9.9');
    await retype('Alternate DNS', '');
    await userEvent.click(button('Apply'));
    await userEvent.click(await screen.findByRole('button', { name: 'Confirm' }));

    await screen.findByText('Applied');
    expect(applies(service)[0].params).toEqual({
      adapter_id: '{E}',
      address: { mode: 'dhcp' },
      dns: ['9.9.9.9'],
    });
  });

  it('disables Apply and says why when a value cannot work', async () => {
    await open();
    await userEvent.click(button('Static IP'));

    await retype('Gateway', '192.168.2.1');
    expect(button('Apply')).toBeDisabled();
    expect(screen.getByText('Gateway 192.168.2.1 is outside 192.168.1.0/24.')).toBeInTheDocument();

    await retype('Gateway', '192.168.1.1');
    await retype('IP address', '192.168.1');
    expect(button('Apply')).toBeDisabled();
    expect(
      screen.getByText('Enter the IP address as four numbers, like 192.168.1.10.'),
    ).toBeInTheDocument();

    await retype('IP address', '192.168.1.255');
    expect(
      screen.getByText('192.168.1.255 is the broadcast address of its subnet.'),
    ).toBeInTheDocument();

    await retype('IP address', '192.168.1.40');
    await retype('Subnet mask or prefix', '255.0.255.0');
    expect(
      screen.getByText('Enter the subnet mask like 255.255.255.0, or a prefix like 24.'),
    ).toBeInTheDocument();

    await retype('Subnet mask or prefix', '255.255.255.0');
    expect(button('Apply')).toBeEnabled();
  });

  it('sends nothing when the confirmation is cancelled', async () => {
    const service = await open();
    await userEvent.click(button('Static IP'));
    await userEvent.click(button('Apply'));

    await userEvent.click(await screen.findByRole('button', { name: 'Cancel' }));

    expect(button('Apply')).toBeInTheDocument();
    expect(applies(service)).toEqual([]);
  });

  it('warns before applying an address another device already answers on', async () => {
    const service = serviceWith();
    service.respond(CHECK_ADDRESS, (params: unknown) => ({
      result: (params as { address: string }).address === '192.168.1.40' ? 'in_use' : 'free',
    }));
    await open(service);
    await userEvent.click(button('Static IP'));
    await retype('IP address', '192.168.1.40');

    await userEvent.click(button('Apply'));

    expect(
      await screen.findByText('192.168.1.40 already answers on the network.'),
    ).toBeInTheDocument();
    await userEvent.click(button('Confirm'));
    await screen.findByText('Applied');
    expect(applies(service)).toHaveLength(1);
  });

  it('renews the lease of a DHCP adapter', async () => {
    const service = await open();

    await userEvent.click(button('Renew lease'));

    expect(await screen.findByText('Lease renewed')).toBeInTheDocument();
    expect(service.recordedRequests.filter((r) => r.method === RENEW)).toEqual([
      { method: RENEW, params: { adapter_id: '{E}' } },
    ]);
  });

  it('has no lease to renew on a fixed address', async () => {
    await open();

    await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Network adapter' }), '{U}');

    expect(button('Renew lease')).toBeDisabled();
  });

  it('has no lease to renew while a DHCP adapter has no link', async () => {
    const unplugged: Adapter = {
      ...ethernet,
      id: '{D}',
      name: 'Ethernet 3',
      connected: false,
      speed_bps: null,
      addresses: [],
    };
    await open(serviceWith([ethernet, unplugged]));

    await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Network adapter' }), '{D}');

    expect(button('Renew lease')).toBeDisabled();
  });

  it('shows in the card when Windows refuses the change', async () => {
    const service = serviceWith();
    service.respond(APPLY, () => {
      throw new ServiceError('change_failed', 'netsh: the parameter is incorrect');
    });
    await open(service);
    await userEvent.click(button('Static IP'));
    await userEvent.click(button('Apply'));

    await userEvent.click(await screen.findByRole('button', { name: 'Confirm' }));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Windows could not change the adapter.',
    );
  });
});
