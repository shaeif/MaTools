import { describe, expect, it } from 'vitest';
import { screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import { ADAPTERS, ADAPTERS_CHANGED, type Adapter } from './adapters';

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
  mac: '00-E0-4C-68-00-01',
  dhcp: false,
  addresses: [{ address: '172.16.5.10', prefix: 16 }],
  gateway: '172.16.0.1',
  dns: ['1.1.1.1', '8.8.8.8'],
  dns_automatic: false,
};

function serviceWith(adapters: Adapter[]) {
  const service = new FakeServiceClient({
    state: 'connected',
    version: '1.0.0',
  });
  service.respond(ADAPTERS, { adapters });
  return service;
}

const field = (name: string) => screen.getByRole('textbox', { name }) as HTMLInputElement;

describe('IP Config', () => {
  it('is a widget titled IP Config', () => {
    renderWidgetWindow(tools['ip-config'], 'large', {
      service: serviceWith([ethernet]),
    });

    expect(screen.getByRole('region', { name: 'IP Config widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'IP Config' })).toBeInTheDocument();
  });

  it("lists the PC's adapters", async () => {
    renderWidgetWindow(tools['ip-config'], 'large', {
      service: serviceWith([ethernet, usb]),
    });

    const picker = await screen.findByRole('combobox', {
      name: 'Network adapter',
    });
    const options = await within(picker).findAllByRole('option');
    expect(options.map((o) => o.textContent)).toEqual([
      'Ethernet – Intel(R) Ethernet Connection I219-V',
      'Ethernet 2 – USB 2.5GbE',
    ]);
  });

  it("shows the chosen adapter's link, address settings and MAC", async () => {
    renderWidgetWindow(tools['ip-config'], 'large', {
      service: serviceWith([ethernet, usb]),
    });

    expect(await screen.findByText('Connected · 1 Gbps')).toBeInTheDocument();
    expect(screen.getByText('192.168.1.23/24')).toBeInTheDocument();
    expect(screen.getByText('8C-16-45-12-34-56')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'DHCP (automatic)' })).toHaveAttribute(
      'aria-pressed',
      'true',
    );
    expect(field('IP address').value).toBe('192.168.1.23');
    expect(field('Subnet mask or prefix').value).toBe('255.255.255.0');
    expect(field('Gateway').value).toBe('192.168.1.1');
    expect(field('Preferred DNS').value).toBe('192.168.1.1');
    expect(field('Alternate DNS').value).toBe('');
    expect(screen.getByRole('button', { name: /DNS/ })).toHaveAttribute('aria-pressed', 'true');
  });

  it('shows another adapter when it is picked', async () => {
    renderWidgetWindow(tools['ip-config'], 'large', {
      service: serviceWith([ethernet, usb]),
    });
    const picker = await screen.findByRole('combobox', {
      name: 'Network adapter',
    });
    await screen.findByText('Connected · 1 Gbps');

    await userEvent.selectOptions(picker, 'Ethernet 2 – USB 2.5GbE');

    expect(screen.getByText('Disconnected · no link')).toBeInTheDocument();
    expect(screen.getByText('172.16.5.10/16')).toBeInTheDocument();
    expect(screen.getByText('Static')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Static IP' })).toHaveAttribute(
      'aria-pressed',
      'true',
    );
    expect(field('Subnet mask or prefix').value).toBe('255.255.0.0');
    expect(field('Preferred DNS').value).toBe('1.1.1.1');
    expect(field('Alternate DNS').value).toBe('8.8.8.8');
  });

  it('starts on the adapter that reaches a network', async () => {
    const virtualSwitch: Adapter = {
      ...ethernet,
      id: '{V}',
      name: 'vEthernet (Default Switch)',
      speed_bps: 10_000_000_000,
      gateway: null,
    };
    renderWidgetWindow(tools['ip-config'], 'large', {
      service: serviceWith([usb, virtualSwitch, ethernet]),
    });

    expect(await screen.findByText('Connected · 1 Gbps')).toBeInTheDocument();
    expect(
      (screen.getByRole('combobox', { name: 'Network adapter' }) as HTMLSelectElement).value,
    ).toBe('{E}');
  });

  it('updates live when a cable is unplugged', async () => {
    const service = serviceWith([ethernet, usb]);
    renderWidgetWindow(tools['ip-config'], 'large', { service });
    await screen.findByText('Connected · 1 Gbps');

    service.emit(ADAPTERS_CHANGED, {
      adapters: [{ ...ethernet, connected: false, speed_bps: null }, usb],
    });

    expect(await screen.findByText('Disconnected · no link')).toBeInTheDocument();
  });

  it('shows Wi-Fi speeds in Mbps and fast links in Gbps', async () => {
    const wifi = {
      ...ethernet,
      id: '{W}',
      name: 'Wi-Fi',
      speed_bps: 866_700_000,
    };
    const fast = {
      ...ethernet,
      id: '{F}',
      name: 'Fast',
      speed_bps: 2_500_000_000,
    };
    renderWidgetWindow(tools['ip-config'], 'large', {
      service: serviceWith([wifi, fast]),
    });
    const picker = await screen.findByRole('combobox', {
      name: 'Network adapter',
    });

    expect(await screen.findByText('Connected · 867 Mbps')).toBeInTheDocument();
    await userEvent.selectOptions(picker, '{F}');
    expect(screen.getByText('Connected · 2.5 Gbps')).toBeInTheDocument();
  });

  it('says when the PC has no adapters', async () => {
    renderWidgetWindow(tools['ip-config'], 'large', {
      service: serviceWith([]),
    });

    expect(await screen.findByText('No network adapters found')).toBeInTheDocument();
  });
});
