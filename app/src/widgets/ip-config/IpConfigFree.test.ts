import { describe, expect, it } from 'vitest';
import { screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import { CHANGED, STATE, type ScanState } from '../scanner/scanner';
import { ADAPTERS, type Adapter } from './adapters';
import { freeAddress, type AddressForm } from './form';

const ethernet: Adapter = {
  id: '{E}',
  name: 'Ethernet',
  description: 'Intel(R) Ethernet Connection I219-V',
  connected: true,
  speed_bps: 1_000_000_000,
  mac: '8C-16-45-12-34-56',
  dhcp: false,
  addresses: [{ address: '192.168.1.23', prefix: 24 }],
  gateway: '192.168.1.1',
  dns: ['192.168.1.1'],
  dns_automatic: false,
};

function scanned(unanswered: string[], answered: string[] = []): ScanState {
  return {
    running: false,
    settings: { target: '192.168.1.0/24', ports: [], concurrency: 64 },
    progress: { checked: 254, total: 254, found: answered.length },
    devices: answered.map((address) => ({
      address,
      mac: null,
      response_ms: 1,
      found_by: 'ping',
      open_ports: [],
      hostname: null,
      vendor: null,
      web_title: null,
      other_macs: [],
    })),
    unanswered,
    unanswered_capped: false,
    started_at: 1,
    finished_at: 2,
    stopped: false,
  };
}

function serviceWith(scan: ScanState | undefined) {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(ADAPTERS, { adapters: [ethernet] });
  if (scan) service.respond(STATE, scan);
  return service;
}

const form = (partial: Partial<AddressForm> = {}): AddressForm => ({
  mode: 'static',
  ip: '192.168.1.23',
  mask: '255.255.255.0',
  gateway: '192.168.1.1',
  dnsAutomatic: false,
  dns1: '',
  dns2: '',
  ...partial,
});

describe('IP Config: a free address from the last scan', () => {
  it('offers an address nothing answered at in the last scan of the subnet', async () => {
    renderWidgetWindow(tools['ip-config'], 'large', {
      service: serviceWith(scanned(['192.168.1.1', '192.168.1.40', '192.168.1.7'])),
    });

    await userEvent.click(
      await screen.findByRole('button', { name: 'Use 192.168.1.7, free in the last scan' }),
    );

    expect(screen.getByRole('textbox', { name: 'IP address' })).toHaveValue('192.168.1.7');
  });

  it('follows a scan that finishes while the widget is open', async () => {
    const service = serviceWith(scanned([]));
    renderWidgetWindow(tools['ip-config'], 'large', { service });
    await screen.findByRole('textbox', { name: 'IP address' });
    expect(screen.queryByRole('button', { name: /free in the last scan/ })).not.toBeInTheDocument();

    service.emit(CHANGED, scanned(['192.168.1.99']));

    await waitFor(() =>
      expect(
        screen.getByRole('button', { name: 'Use 192.168.1.99, free in the last scan' }),
      ).toBeInTheDocument(),
    );
  });

  it('picks only addresses of the form’s subnet that are not the gateway, its own or answered', () => {
    const scan = scanned(
      ['10.0.0.5', '192.168.1.0', '192.168.1.1', '192.168.1.23', '192.168.1.255', '192.168.1.60'],
      ['192.168.1.50'],
    );

    expect(freeAddress(form(), scan)).toBe('192.168.1.60');
    expect(freeAddress(form({ mask: '255.255.0.0', ip: '10.0.0.2', gateway: '' }), scan)).toBe(
      '10.0.0.5',
    );
    expect(freeAddress(form({ ip: '172.16.0.2' }), scan)).toBeNull();
    expect(freeAddress(form({ ip: 'nonsense' }), scan)).toBeNull();
    expect(freeAddress(form(), undefined)).toBeNull();
  });
});
