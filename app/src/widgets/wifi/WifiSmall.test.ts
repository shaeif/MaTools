import { describe, expect, it } from 'vitest';
import { screen } from '@testing-library/svelte';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import { CHANGED, STATE, type WifiState } from './wifi';

const lab: WifiState = {
  adapter: 'Intel(R) Wi-Fi 6 AX201 160MHz',
  connection: {
    ssid: 'Lab-5G',
    signal: 78,
    frequency_mhz: 5180,
    channel: 36,
    width_mhz: 80,
    link_mbps: 866,
    security: 'wpa3_personal',
    generation: 6,
  },
  networks: [],
};

function open(state: WifiState = lab) {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(STATE, state);
  renderWidgetWindow(tools.wifi, 'small', { service });
  return service;
}

describe('Wi-Fi: small widget', () => {
  it('shows the connected network, its signal, band and channel', async () => {
    open();

    expect(await screen.findByText('Lab-5G')).toBeInTheDocument();
    expect(screen.getByText('Connected')).toBeInTheDocument();
    expect(screen.getByText('78%')).toBeInTheDocument();
    expect(screen.getByRole('img', { name: 'Signal 4 of 4' })).toBeInTheDocument();
    expect(screen.getByText('5 GHz · ch 36')).toBeInTheDocument();
  });

  it('updates live', async () => {
    const service = open();
    await screen.findByText('78%');

    service.emit(CHANGED, { ...lab, connection: { ...lab.connection!, signal: 41 } });

    expect(await screen.findByText('41%')).toBeInTheDocument();
    expect(screen.getByRole('img', { name: 'Signal 2 of 4' })).toBeInTheDocument();
  });

  it('says when the PC is not connected', async () => {
    open({ ...lab, connection: null });

    expect(await screen.findByText('Not connected')).toBeInTheDocument();
    expect(screen.queryByText('Lab-5G')).not.toBeInTheDocument();
  });
});
