import { describe, expect, it } from 'vitest';
import { screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { ADAPTERS, type Adapter } from '../ip-config/adapters';
import { tools } from '../registry';
import {
  PUBLIC_IP,
  SAMPLE,
  STATE,
  bytes,
  rate,
  scaleTop,
  type AdapterTraffic,
  type TrafficState,
} from './traffic';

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

const wifi: Adapter = {
  ...ethernet,
  id: '{WIFI}',
  name: 'Wi-Fi',
  speed_bps: 866_000_000,
  addresses: [{ address: '10.0.0.7', prefix: 24 }],
  gateway: null,
};

const eth: AdapterTraffic = {
  adapter_id: '{ETH}',
  now: { received_bps: 12_400_000, sent_bps: 1_100_000 },
  received_today: 3_820_000_000,
  sent_today: 412_000_000,
  history: [
    { received_bps: 8_000_000, sent_bps: 900_000 },
    { received_bps: 12_400_000, sent_bps: 1_100_000 },
  ],
};

const wifiTraffic: AdapterTraffic = {
  adapter_id: '{WIFI}',
  now: { received_bps: 2_000, sent_bps: 500 },
  received_today: 1_500,
  sent_today: 0,
  history: [{ received_bps: 2_000, sent_bps: 500 }],
};

function serviceWith(state: TrafficState) {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(ADAPTERS, { adapters: [wifi, ethernet] });
  service.respond(STATE, state);
  return service;
}

function open(service: FakeServiceClient) {
  return renderWidgetWindow(tools.traffic, 'large', { service });
}

const fact = (name: string) => screen.getByText(name).nextElementSibling?.textContent?.trim();

describe('Traffic', () => {
  it('is a widget titled Traffic', () => {
    open(serviceWith({ adapters: [] }));

    expect(screen.getByRole('region', { name: 'Traffic widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Traffic' })).toBeInTheDocument();
  });

  it('watches the adapter with a gateway: its speeds, totals and address', async () => {
    open(serviceWith({ adapters: [wifiTraffic, eth] }));

    await waitFor(() =>
      expect(screen.getByRole('combobox', { name: 'Adapter' })).toHaveDisplayValue(
        'Ethernet – 1 Gbps',
      ),
    );
    await waitFor(() => expect(fact('Received today')).toBe('3.82 GB'));
    expect(fact('Sent today')).toBe('412 MB');
    expect(fact('Local IP')).toBe('192.168.1.23');
    expect(
      screen.getByRole('img', {
        name: 'Traffic over the last 60 seconds: download 12.4 Mbps, upload 1.1 Mbps',
      }),
    ).toBeInTheDocument();
  });

  it('updates with every second’s sample', async () => {
    const service = serviceWith({ adapters: [eth] });
    open(service);
    await waitFor(() => expect(fact('Received today')).toBe('3.82 GB'));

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

    await waitFor(() =>
      expect(
        screen.getByRole('img', {
          name: 'Traffic over the last 60 seconds: download 250 Mbps, upload 640 bps',
        }),
      ).toBeInTheDocument(),
    );
    expect(fact('Received today')).toBe('3.85 GB');
  });

  it('switches to another adapter', async () => {
    open(serviceWith({ adapters: [wifiTraffic, eth] }));
    const select = await screen.findByRole('combobox', { name: 'Adapter' });
    await waitFor(() => expect(select).toHaveDisplayValue('Ethernet – 1 Gbps'));

    await userEvent.selectOptions(select, 'Wi-Fi – 866 Mbps');

    expect(fact('Local IP')).toBe('10.0.0.7');
    expect(fact('Received today')).toBe('1.50 KB');
  });

  it('asks for the public IP only when clicked, then can copy it', async () => {
    const user = userEvent.setup();
    const service = serviceWith({ adapters: [eth] });
    service.respond(PUBLIC_IP, { address: '198.51.100.24' });
    open(service);
    await waitFor(() => expect(fact('Received today')).toBe('3.82 GB'));
    expect(service.recordedRequests.some((r) => r.method === PUBLIC_IP)).toBe(false);
    expect(screen.getByRole('button', { name: 'Copy public IP' })).toBeDisabled();

    await user.click(screen.getByRole('button', { name: 'Show public IP' }));

    await waitFor(() => expect(fact('Public IP')).toBe('198.51.100.24'));
    await user.click(screen.getByRole('button', { name: 'Copy public IP' }));
    expect(await navigator.clipboard.readText()).toBe('198.51.100.24');
  });

  it('says when the public IP cannot be found', async () => {
    const service = serviceWith({ adapters: [eth] });
    service.respond(PUBLIC_IP, () => {
      throw new ServiceError('public_ip_unknown');
    });
    open(service);

    await userEvent.click(await screen.findByRole('button', { name: 'Show public IP' }));

    expect(await screen.findByText('The public IP could not be found.')).toBeInTheDocument();
  });
});

describe('traffic numbers', () => {
  it('writes speeds with units', () => {
    expect(rate(12_400_000)).toEqual({ value: '12.4', unit: 'Mbps' });
    expect(rate(1_100_000)).toEqual({ value: '1.1', unit: 'Mbps' });
    expect(rate(250_000_000)).toEqual({ value: '250', unit: 'Mbps' });
    expect(rate(2_500_000_000)).toEqual({ value: '2.5', unit: 'Gbps' });
    expect(rate(640)).toEqual({ value: '640', unit: 'bps' });
  });

  it('writes byte counts with units', () => {
    expect(bytes(3_820_000_000)).toBe('3.82 GB');
    expect(bytes(412_000_000)).toBe('412 MB');
    expect(bytes(15_300)).toBe('15.3 KB');
    expect(bytes(999)).toBe('999 B');
  });

  it('scales the graph to a round number above the fastest second', () => {
    expect(scaleTop([{ received_bps: 12_400_000, sent_bps: 1_100_000 }])).toBe(20_000_000);
    expect(scaleTop([{ received_bps: 4_000_000, sent_bps: 0 }])).toBe(5_000_000);
    expect(scaleTop([])).toBe(1000);
  });
});
