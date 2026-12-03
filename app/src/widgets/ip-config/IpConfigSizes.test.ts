import { describe, expect, it } from 'vitest';
import { screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import { ADAPTERS, ADAPTERS_CHANGED, APPLY, CHECK_ADDRESS, type Adapter } from './adapters';
import { PRESETS, type Preset } from './presets';

const ethernet: Adapter = {
  id: '{E}',
  name: 'Ethernet',
  description: 'Intel(R) Ethernet Connection I219-V',
  connected: true,
  speed_bps: 1_000_000_000,
  mac: null,
  dhcp: true,
  addresses: [{ address: '192.168.1.23', prefix: 24 }],
  gateway: '192.168.1.1',
  dns: ['192.168.1.1'],
  dns_automatic: true,
};

const office: Preset = {
  id: 'p2',
  name: 'Office',
  address: { mode: 'static', address: '192.168.10.50', prefix: 24, gateway: '192.168.10.1' },
  dns: ['192.168.10.2'],
};

const officeApplied: Adapter = {
  ...ethernet,
  dhcp: false,
  addresses: [{ address: '192.168.10.50', prefix: 24 }],
  gateway: '192.168.10.1',
};

function serviceWith() {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(ADAPTERS, { adapters: [ethernet] });
  service.respond(PRESETS, {
    presets: [{ id: 'p1', name: 'Home', address: { mode: 'dhcp' }, dns: null }, office],
  });
  service.respond(CHECK_ADDRESS, { result: 'free' });
  service.respond(APPLY, { adapters: [officeApplied] });
  return service;
}

describe('IP Config: medium widget', () => {
  it("shows the adapter's address, gateway and mode", async () => {
    renderWidgetWindow(tools['ip-config'], 'medium', { service: serviceWith() });

    expect(await screen.findByText('Ethernet · Connected · 1 Gbps')).toBeInTheDocument();
    expect(screen.getByText('192.168.1.23')).toBeInTheDocument();
    expect(screen.getByText('/24')).toBeInTheDocument();
    expect(screen.getByText('192.168.1.1')).toBeInTheDocument();
    expect(screen.getByText('DHCP')).toBeInTheDocument();
  });

  it('applies a Preset after an inline confirmation', async () => {
    const service = serviceWith();
    renderWidgetWindow(tools['ip-config'], 'medium', { service });

    await userEvent.click(await screen.findByRole('button', { name: 'Office' }));
    expect(await screen.findByText('Apply Office to Ethernet?')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Confirm' }));

    expect(await screen.findByText('Applied Office')).toBeInTheDocument();
    expect(screen.getByText('192.168.10.50')).toBeInTheDocument();
    expect(screen.getByText('Static')).toBeInTheDocument();
    expect(service.recordedRequests.filter((r) => r.method === APPLY)).toEqual([
      {
        method: APPLY,
        params: { adapter_id: '{E}', address: office.address, dns: office.dns },
      },
    ]);
  });

  it('sends nothing when the confirmation is cancelled', async () => {
    const service = serviceWith();
    renderWidgetWindow(tools['ip-config'], 'medium', { service });

    await userEvent.click(await screen.findByRole('button', { name: 'Office' }));
    await userEvent.click(await screen.findByRole('button', { name: 'Cancel' }));

    expect(screen.getByRole('button', { name: 'Office' })).toBeInTheDocument();
    expect(service.recordedRequests.filter((r) => r.method === APPLY)).toEqual([]);
  });

  it('opens the full settings', async () => {
    const { window } = renderWidgetWindow(tools['ip-config'], 'medium', { service: serviceWith() });

    await userEvent.click(await screen.findByRole('button', { name: 'Open full settings' }));

    expect(await screen.findByRole('combobox', { name: 'Network adapter' })).toBeInTheDocument();
    expect(window.recordedSizes).toEqual(['large']);
  });

  it('follows changes made in another IP Config widget', async () => {
    const service = serviceWith();
    renderWidgetWindow(tools['ip-config'], 'medium', { service });
    await screen.findByText('192.168.1.23');

    service.emit(ADAPTERS_CHANGED, { adapters: [officeApplied] });

    expect(await screen.findByText('192.168.10.50')).toBeInTheDocument();
  });
});

describe('IP Config: small widget', () => {
  it('shows the adapter, its address and whether it uses DHCP', async () => {
    renderWidgetWindow(tools['ip-config'], 'small', { service: serviceWith() });

    expect(await screen.findByText('Ethernet')).toBeInTheDocument();
    expect(screen.getByText('192.168.1.23')).toBeInTheDocument();
    expect(screen.getByText('/24 · 1 Gbps')).toBeInTheDocument();
    expect(screen.getByText('DHCP')).toBeInTheDocument();
  });

  it('follows changes made in another IP Config widget', async () => {
    const service = serviceWith();
    renderWidgetWindow(tools['ip-config'], 'small', { service });
    await screen.findByText('192.168.1.23');

    service.emit(ADAPTERS_CHANGED, { adapters: [officeApplied] });

    expect(await screen.findByText('192.168.10.50')).toBeInTheDocument();
    expect(screen.getByText('Static')).toBeInTheDocument();
  });
});

describe('IP Config: changing size', () => {
  it('keeps the adapter picked in the large widget', async () => {
    const usb: Adapter = {
      ...ethernet,
      id: '{U}',
      name: 'Ethernet 2',
      addresses: [{ address: '172.16.5.10', prefix: 16 }],
    };
    const service = serviceWith();
    service.respond(ADAPTERS, { adapters: [ethernet, usb] });
    renderWidgetWindow(tools['ip-config'], 'large', { service });
    const picker = await screen.findByRole('combobox', { name: 'Network adapter' });
    await screen.findByText('Connected · 1 Gbps');
    await userEvent.selectOptions(picker, '{U}');

    await userEvent.click(screen.getByRole('button', { name: 'More options' }));
    await userEvent.click(screen.getByRole('radio', { name: 'Small' }));

    expect(await screen.findByText('172.16.5.10')).toBeInTheDocument();
  });
});
