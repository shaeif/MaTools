import { describe, expect, it } from 'vitest';
import { screen, waitFor } from '@testing-library/svelte';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { ADAPTERS, type Adapter } from '../ip-config/adapters';
import { tools } from '../registry';
import { SAMPLE, STATE, type TrafficState } from './traffic';

const ethernet: Adapter = {
  id: '{ETH}',
  name: 'Ethernet',
  description: 'Intel I219-V',
  connected: true,
  speed_bps: 1_000_000_000,
  mac: null,
  dhcp: true,
  addresses: [{ address: '192.168.1.23', prefix: 24 }],
  gateway: '192.168.1.1',
  dns: [],
  dns_automatic: true,
};

const hyperV: Adapter = {
  ...ethernet,
  id: '{VSWITCH}',
  name: 'vEthernet (Default Switch)',
  gateway: null,
};

const state: TrafficState = {
  adapters: [
    {
      adapter_id: '{VSWITCH}',
      now: { received_bps: 0, sent_bps: 0 },
      received_today: 0,
      sent_today: 0,
      history: [],
    },
    {
      adapter_id: '{ETH}',
      now: { received_bps: 12_400_000, sent_bps: 1_100_000 },
      received_today: 3_820_000_000,
      sent_today: 412_000_000,
      history: [
        { received_bps: 8_000_000, sent_bps: 900_000 },
        { received_bps: 12_400_000, sent_bps: 1_100_000 },
      ],
    },
  ],
};

function open() {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(ADAPTERS, { adapters: [hyperV, ethernet] });
  service.respond(STATE, state);
  renderWidgetWindow(tools.traffic, 'small', { service });
  return service;
}

const speed = (label: string) =>
  screen
    .getByText(label)
    .parentElement?.textContent?.replace(label, '')
    .replace(/\s+/g, ' ')
    .trim();

describe('Traffic: small widget', () => {
  it('shows the adapter with a gateway, its speeds and the last minute of downloads', async () => {
    open();

    expect(await screen.findByText('Ethernet')).toBeInTheDocument();
    await waitFor(() => expect(speed('Download')).toBe('12.4 Mbps'));
    expect(speed('Upload')).toBe('1.1 Mbps');
    expect(
      screen.getByRole('img', { name: 'Download over the last 60 seconds' }),
    ).toBeInTheDocument();
  });

  it('updates every second', async () => {
    const service = open();
    await waitFor(() => expect(speed('Download')).toBe('12.4 Mbps'));

    service.emit(SAMPLE, {
      adapters: [
        {
          adapter_id: '{ETH}',
          now: { received_bps: 250_000_000, sent_bps: 640 },
          received_today: 3_851_250_000,
          sent_today: 412_000_080,
        },
      ],
    });

    await waitFor(() => expect(speed('Download')).toBe('250 Mbps'));
    expect(speed('Upload')).toBe('640 bps');
  });
});
