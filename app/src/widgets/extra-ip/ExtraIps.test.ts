import { describe, expect, it } from 'vitest';
import { screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { ADAPTERS, ADAPTERS_CHANGED, type Adapter } from '../ip-config/adapters';
import { tools } from '../registry';
import { ADD_ADDRESS, REMOVE_ADDRESS, REMOVE_EXTRA } from './extraIps';

const lab: Adapter = {
  id: '{LAB}',
  name: 'Ethernet 2',
  description: 'USB 2.5GbE',
  connected: true,
  speed_bps: null,
  mac: null,
  dhcp: false,
  addresses: [
    { address: '192.168.50.1', prefix: 24 },
    { address: '10.1.1.250', prefix: 24 },
  ],
  gateway: null,
  dns: [],
  dns_automatic: false,
};

const wifi: Adapter = {
  ...lab,
  id: '{WIFI}',
  name: 'Wi-Fi',
  dhcp: true,
  addresses: [{ address: '192.168.1.23', prefix: 24 }],
};

function serviceWith(adapters: Adapter[]) {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(ADAPTERS, { adapters });
  return service;
}

function open(service: FakeServiceClient) {
  return renderWidgetWindow(tools['extra-ip'], 'large', { service });
}

const rows = () =>
  [...screen.getByRole('list', { name: 'Addresses on this interface' }).querySelectorAll('li')].map(
    (li) => li.textContent?.replace(/\s+/g, ' ').trim(),
  );

const requests = (service: FakeServiceClient, method: string) =>
  service.recordedRequests.filter((r) => r.method === method).map((r) => r.params);

describe('Extra IPs', () => {
  it('is a widget titled Extra IPs', () => {
    open(serviceWith([]));

    expect(screen.getByRole('region', { name: 'Extra IPs widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Extra IPs' })).toBeInTheDocument();
  });

  it('starts on the adapter with a fixed address and lists its addresses, main first', async () => {
    open(serviceWith([wifi, lab]));

    await waitFor(() =>
      expect(screen.getByRole('combobox', { name: 'Interface' })).toHaveDisplayValue(
        'Ethernet 2 – static 192.168.50.1/24',
      ),
    );
    expect(rows()).toEqual(['192.168.50.1 /24 Main address', '10.1.1.250 /24 Extra address']);
  });

  it('locks the main address: it has no remove button', async () => {
    open(serviceWith([lab]));

    const list = await screen.findByRole('list', { name: 'Addresses on this interface' });
    expect(within(list).getByLabelText('Main address, locked')).toBeInTheDocument();
    expect(within(list).queryByRole('button', { name: 'Remove 192.168.50.1' })).toBeNull();
    expect(within(list).getByRole('button', { name: 'Remove 10.1.1.250' })).toBeEnabled();
  });

  it('adds an address with a mask or a prefix', async () => {
    const service = serviceWith([lab]);
    service.respond(ADD_ADDRESS, ({ address, prefix }: { address: string; prefix: number }) => ({
      adapters: [{ ...lab, addresses: [...lab.addresses, { address, prefix }] }],
    }));
    open(service);

    await userEvent.type(await screen.findByRole('textbox', { name: 'Add IP' }), '172.16.0.250');
    const mask = screen.getByRole('textbox', { name: 'Mask or prefix' });
    await userEvent.clear(mask);
    await userEvent.type(mask, '255.255.0.0');
    await userEvent.click(screen.getByRole('button', { name: 'Add' }));

    expect(requests(service, ADD_ADDRESS)).toEqual([
      { adapter_id: '{LAB}', address: '172.16.0.250', prefix: 16 },
    ]);
    await waitFor(() => expect(rows()).toHaveLength(3));
    expect(rows()[2]).toBe('172.16.0.250 /16 Extra address');
    expect(screen.getByRole('textbox', { name: 'Add IP' })).toHaveValue('');
  });

  it('says inline when the address or mask is not valid', async () => {
    open(serviceWith([lab]));

    await userEvent.type(await screen.findByRole('textbox', { name: 'Add IP' }), '172.16.0');

    expect(screen.getByText('Type an IPv4 address, like 172.16.0.250.')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Add' })).toBeDisabled();
  });

  it('removes an extra address', async () => {
    const service = serviceWith([lab]);
    service.respond(REMOVE_ADDRESS, { adapters: [{ ...lab, addresses: [lab.addresses[0]] }] });
    open(service);

    await userEvent.click(await screen.findByRole('button', { name: 'Remove 10.1.1.250' }));

    expect(requests(service, REMOVE_ADDRESS)).toEqual([
      { adapter_id: '{LAB}', address: '10.1.1.250' },
    ]);
    await waitFor(() => expect(rows()).toEqual(['192.168.50.1 /24 Main address']));
  });

  it('removes every extra address at once', async () => {
    const service = serviceWith([lab]);
    service.respond(REMOVE_EXTRA, { adapters: [{ ...lab, addresses: [lab.addresses[0]] }] });
    open(service);

    await userEvent.click(await screen.findByRole('button', { name: 'Remove all extra' }));

    expect(requests(service, REMOVE_EXTRA)).toEqual([{ adapter_id: '{LAB}' }]);
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Remove all extra' })).toBeDisabled(),
    );
  });

  it('explains that an adapter on DHCP needs a fixed main address', async () => {
    open(serviceWith([wifi]));

    expect(await screen.findByRole('note')).toHaveTextContent(
      'Wi-Fi gets its address from DHCP. Extra IPs need a fixed main address: set one in IP Config first.',
    );
    expect(screen.queryByRole('textbox', { name: 'Add IP' })).toBeNull();
  });

  it('follows the chosen adapter and changes made elsewhere', async () => {
    const service = serviceWith([lab, wifi]);
    open(service);
    const select = await screen.findByRole('combobox', { name: 'Interface' });
    await waitFor(() => expect(rows()).toHaveLength(2));

    service.emit(ADAPTERS_CHANGED, { adapters: [{ ...lab, addresses: [lab.addresses[0]] }, wifi] });
    await waitFor(() => expect(rows()).toEqual(['192.168.50.1 /24 Main address']));

    await userEvent.selectOptions(select, 'Wi-Fi – DHCP');
    expect(await screen.findByRole('note')).toHaveTextContent('Wi-Fi gets its address from DHCP.');
  });

  it('says why a change was refused', async () => {
    const service = serviceWith([lab]);
    service.respond(ADD_ADDRESS, () => {
      throw new ServiceError('address_in_use');
    });
    open(service);

    await userEvent.type(await screen.findByRole('textbox', { name: 'Add IP' }), '192.168.1.23');
    await userEvent.click(screen.getByRole('button', { name: 'Add' }));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'That address is already on this PC.',
    );
  });
});
