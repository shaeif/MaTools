import { describe, expect, it } from 'vitest';
import { screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import { ADAPTERS, APPLY, CHECK_ADDRESS, type Adapter } from './adapters';
import {
  DELETE_PRESET,
  PRESETS,
  PRESETS_CHANGED,
  RENAME_PRESET,
  SAVE_PRESET,
  type Preset,
} from './presets';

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

const home: Preset = { id: 'p1', name: 'Home', address: { mode: 'dhcp' }, dns: null };
const lab: Preset = {
  id: 'p2',
  name: 'Lab 10.0.0.x',
  address: { mode: 'static', address: '10.0.0.200', prefix: 24, gateway: null },
  dns: [],
};

function serviceWith(presets: Preset[] = [home, lab]) {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(ADAPTERS, { adapters: [ethernet] });
  service.respond(CHECK_ADDRESS, { result: 'free' });
  service.respond(APPLY, { adapters: [ethernet] });
  service.respond(PRESETS, { presets });
  return service;
}

async function open(service = serviceWith()) {
  renderWidgetWindow(tools['ip-config'], 'large', { service });
  await screen.findByText('Connected · 1 Gbps');
  return service;
}

const presetList = () => screen.getByRole('group', { name: 'Presets' });
const requests = (service: FakeServiceClient, method: string) =>
  service.recordedRequests.filter((r) => r.method === method);

describe('IP Config: Presets', () => {
  it('shows the saved Presets', async () => {
    await open();

    expect(await within(presetList()).findByRole('button', { name: 'Home' })).toBeInTheDocument();
    expect(within(presetList()).getByRole('button', { name: 'Lab 10.0.0.x' })).toBeInTheDocument();
  });

  it('applies a Preset in one click, after an inline confirmation', async () => {
    const service = await open();

    await userEvent.click(await screen.findByRole('button', { name: 'Lab 10.0.0.x' }));
    expect(await screen.findByText('Apply Lab 10.0.0.x to Ethernet?')).toBeInTheDocument();
    expect((screen.getByRole('textbox', { name: 'IP address' }) as HTMLInputElement).value).toBe(
      '10.0.0.200',
    );
    await userEvent.click(screen.getByRole('button', { name: 'Confirm' }));

    await screen.findByText('Applied');
    expect(requests(service, APPLY)).toEqual([
      {
        method: APPLY,
        params: {
          adapter_id: '{E}',
          address: { mode: 'static', address: '10.0.0.200', prefix: 24, gateway: null },
          dns: [],
        },
      },
    ]);
  });

  it('saves the current settings as a named Preset', async () => {
    const service = serviceWith([]);
    service.respond(SAVE_PRESET, (params: unknown) => ({
      presets: [{ id: 'p1', ...(params as object) }],
    }));
    await open(service);

    await userEvent.click(screen.getByRole('button', { name: 'Static IP' }));
    await userEvent.click(screen.getByRole('button', { name: '+ Save' }));
    await userEvent.type(screen.getByRole('textbox', { name: 'Preset name' }), 'Office');
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));

    expect(await within(presetList()).findByRole('button', { name: 'Office' })).toBeInTheDocument();
    expect(requests(service, SAVE_PRESET)).toEqual([
      {
        method: SAVE_PRESET,
        params: {
          name: 'Office',
          address: {
            mode: 'static',
            address: '192.168.1.23',
            prefix: 24,
            gateway: '192.168.1.1',
          },
          dns: ['192.168.1.1'],
        },
      },
    ]);
  });

  it('says when a Preset name is taken', async () => {
    const service = serviceWith();
    service.respond(SAVE_PRESET, () => {
      throw new ServiceError('name_taken');
    });
    await open(service);

    await userEvent.click(screen.getByRole('button', { name: '+ Save' }));
    await userEvent.type(screen.getByRole('textbox', { name: 'Preset name' }), 'home');
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'There is already a Preset with that name.',
    );
  });

  it('renames a Preset', async () => {
    const service = serviceWith();
    service.respond(RENAME_PRESET, { presets: [home, { ...lab, name: 'Lab bench' }] });
    await open(service);

    await userEvent.click(await screen.findByRole('button', { name: 'Edit' }));
    await userEvent.click(screen.getByRole('button', { name: 'Lab 10.0.0.x' }));
    const name = screen.getByRole('textbox', { name: 'Preset name' });
    expect(name).toHaveValue('Lab 10.0.0.x');
    await userEvent.clear(name);
    await userEvent.type(name, 'Lab bench');
    await userEvent.click(screen.getByRole('button', { name: 'Rename' }));

    expect(
      await within(presetList()).findByRole('button', { name: 'Lab bench' }),
    ).toBeInTheDocument();
    expect(requests(service, RENAME_PRESET)).toEqual([
      { method: RENAME_PRESET, params: { id: 'p2', name: 'Lab bench' } },
    ]);
    expect(requests(service, APPLY)).toEqual([]);
  });

  it('deletes a Preset', async () => {
    const service = serviceWith();
    service.respond(DELETE_PRESET, { presets: [lab] });
    await open(service);

    await userEvent.click(await screen.findByRole('button', { name: 'Edit' }));
    await userEvent.click(screen.getByRole('button', { name: 'Home' }));
    await userEvent.click(screen.getByRole('button', { name: 'Delete' }));

    await screen.findByText('Deleted');
    expect(within(presetList()).queryByRole('button', { name: 'Home' })).toBeNull();
    expect(requests(service, DELETE_PRESET)).toEqual([
      { method: DELETE_PRESET, params: { id: 'p1' } },
    ]);
  });

  it('shows Presets another widget saved', async () => {
    const service = await open(serviceWith([]));

    service.emit(PRESETS_CHANGED, { presets: [home] });

    expect(await within(presetList()).findByRole('button', { name: 'Home' })).toBeInTheDocument();
  });
});
