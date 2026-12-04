import { describe, expect, it } from 'vitest';
import { screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { ADAPTERS, type Adapter } from '../ip-config/adapters';
import { tools } from '../registry';
import {
  CHANGED,
  REMOVE,
  SAVE,
  STATE,
  WAKE,
  broadcastOf,
  type DeviceDraft,
  type WolDevice,
  type WolState,
} from './wol';

const ethernet: Adapter = {
  id: '{E}',
  name: 'Ethernet',
  description: 'Intel I219-V',
  connected: true,
  speed_bps: 1_000_000_000,
  mac: '3C-7C-3F-00-00-01',
  dhcp: true,
  addresses: [{ address: '192.168.50.23', prefix: 24 }],
  gateway: '192.168.50.1',
  dns: [],
  dns_automatic: true,
};

const nas: WolDevice = {
  id: 1,
  name: 'nas.lab',
  mac: '00-11-32-9A-BC-DE',
  address: '192.168.50.255',
  port: 9,
  last_woken_at: null,
};

function serviceWith(state: WolState) {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(STATE, state);
  service.respond(ADAPTERS, { adapters: [ethernet] });
  return service;
}

function open(service: FakeServiceClient) {
  return renderWidgetWindow(tools.wol, 'large', { service });
}

const rows = () =>
  [...screen.getByRole('list', { name: 'Saved devices' }).querySelectorAll('li')].map((li) =>
    li.textContent?.replace(/\s+/g, ' ').trim(),
  );

describe('Wake-on-LAN', () => {
  it('is a widget titled Wake-on-LAN', () => {
    open(serviceWith({ devices: [] }));

    expect(screen.getByRole('region', { name: 'Wake-on-LAN widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Wake-on-LAN' })).toBeInTheDocument();
  });

  it('lists the saved devices', async () => {
    open(serviceWith({ devices: [nas] }));

    await waitFor(() => expect(rows()).toEqual(['nas.lab 00-11-32-9A-BC-DE 192.168.50.255 Wake']));
  });

  it('wakes a saved device in one click and confirms it', async () => {
    const service = serviceWith({ devices: [nas] });
    service.respond(WAKE, { devices: [{ ...nas, last_woken_at: Date.now() }] });
    open(service);

    await userEvent.click(await screen.findByRole('button', { name: 'Wake nas.lab' }));

    expect(service.recordedRequests).toContainEqual({
      method: WAKE,
      params: { mac: '00-11-32-9A-BC-DE', address: '192.168.50.255', port: 9 },
    });
    expect(await screen.findByText('Magic packet sent to nas.lab')).toBeInTheDocument();
    expect(rows()[0]).toContain('Woken just now');
  });

  it('saves a new device, sending to this network’s broadcast address by default', async () => {
    const service = serviceWith({ devices: [] });
    service.respond(SAVE, (draft: DeviceDraft) => ({
      devices: [{ ...draft, id: 1, mac: '70-85-C2-11-22-44', last_woken_at: null }],
    }));
    open(service);
    const sendTo = await screen.findByRole('textbox', { name: 'Send to' });
    await waitFor(() => expect(sendTo).toHaveValue('192.168.50.255'));

    await userEvent.type(screen.getByRole('textbox', { name: 'Name' }), 'Lab PC 3');
    await userEvent.type(screen.getByRole('textbox', { name: 'MAC address' }), '7085c2112244');
    await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Port' }), '7');
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));

    expect(service.recordedRequests).toContainEqual({
      method: SAVE,
      params: { name: 'Lab PC 3', mac: '7085c2112244', address: '192.168.50.255', port: 7 },
    });
    await waitFor(() => expect(rows()[0]).toContain('Lab PC 3'));
    expect(screen.getByRole('textbox', { name: 'Name' })).toHaveValue('');
  });

  it('wakes a device that is not saved', async () => {
    const service = serviceWith({ devices: [] });
    service.respond(WAKE, { devices: [] });
    open(service);
    const mac = await screen.findByRole('textbox', { name: 'MAC address' });
    await waitFor(() => expect(mac).toBeEnabled());

    await userEvent.type(mac, '70-85-C2-11-22-44');
    const sendTo = screen.getByRole('textbox', { name: 'Send to' });
    await userEvent.clear(sendTo);
    await userEvent.type(sendTo, '10.0.0.255');
    await userEvent.click(screen.getByRole('button', { name: 'Wake' }));

    expect(service.recordedRequests).toContainEqual({
      method: WAKE,
      params: { mac: '70-85-C2-11-22-44', address: '10.0.0.255', port: 9 },
    });
    expect(await screen.findByText('Magic packet sent to 70-85-C2-11-22-44')).toBeInTheDocument();
  });

  it('removes a saved device', async () => {
    const service = serviceWith({ devices: [nas] });
    service.respond(REMOVE, { devices: [] });
    open(service);

    await userEvent.click(await screen.findByRole('button', { name: 'Remove nas.lab' }));

    expect(service.recordedRequests).toContainEqual({ method: REMOVE, params: { id: 1 } });
    expect(await screen.findByText(/No saved devices yet/)).toBeInTheDocument();
  });

  it('follows devices saved elsewhere', async () => {
    const service = serviceWith({ devices: [] });
    open(service);
    await screen.findByText(/No saved devices yet/);

    service.emit(CHANGED, { devices: [nas] });

    await waitFor(() => expect(rows()).toHaveLength(1));
  });

  it('says when a MAC address is not one', async () => {
    const service = serviceWith({ devices: [] });
    service.respond(WAKE, () => {
      throw new ServiceError('invalid_mac');
    });
    open(service);
    const mac = await screen.findByRole('textbox', { name: 'MAC address' });
    await waitFor(() => expect(mac).toBeEnabled());

    await userEvent.type(mac, '70-85');
    await userEvent.click(screen.getByRole('button', { name: 'Wake' }));

    expect(await screen.findByRole('alert')).toHaveTextContent('Type a MAC address');
  });

  it('works out broadcast addresses', () => {
    expect(broadcastOf('192.168.50.23', 24)).toBe('192.168.50.255');
    expect(broadcastOf('10.20.30.40', 22)).toBe('10.20.31.255');
    expect(broadcastOf('172.16.5.4', 32)).toBe('172.16.5.4');
  });
});
