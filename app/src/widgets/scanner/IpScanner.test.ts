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
  FOUND,
  PROGRESS,
  START,
  STATE,
  STOP,
  type Device,
  type ScanSettings,
  type ScanState,
} from './scanner';

const office: Adapter = {
  id: '{O}',
  name: 'Wi-Fi',
  description: 'Intel Wi-Fi',
  connected: true,
  speed_bps: null,
  mac: null,
  dhcp: true,
  addresses: [{ address: '192.168.1.37', prefix: 24 }],
  gateway: '192.168.1.1',
  dns: [],
  dns_automatic: true,
};

const lab: Adapter = {
  ...office,
  id: '{L}',
  name: 'Lab',
  addresses: [{ address: '10.20.0.5', prefix: 16 }],
};

const never: ScanState = {
  running: false,
  settings: null,
  progress: { checked: 0, total: 0, found: 0 },
  devices: [],
  started_at: null,
  finished_at: null,
  stopped: false,
};

function device(partial: Partial<Device> = {}): Device {
  return {
    address: '192.168.1.1',
    mac: '9C-C9-EB-18-5E-9F',
    response_ms: 1.2,
    found_by: 'ping',
    open_ports: [],
    hostname: null,
    vendor: null,
    web_title: null,
    ...partial,
  };
}

function running(settings: ScanSettings, total = 254): ScanState {
  return {
    ...never,
    running: true,
    settings,
    progress: { checked: 0, total, found: 0 },
    started_at: 1,
  };
}

function serviceWith(state: ScanState, adapters: Adapter[] = [office]) {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(ADAPTERS, { adapters });
  service.respond(STATE, state);
  service.respond(START, (settings: ScanSettings) => running(settings));
  return service;
}

function open(service: FakeServiceClient) {
  return renderWidgetWindow(tools.scanner, 'large', { service });
}

const target = () => screen.getByRole('textbox', { name: 'Addresses' }) as HTMLInputElement;
const ports = () => screen.getByRole('textbox', { name: 'Ports' }) as HTMLInputElement;
const atOnce = () => screen.getByRole('spinbutton', { name: 'At once' }) as HTMLInputElement;
const scanButton = () => screen.getByRole('button', { name: 'Scan' });
const rows = () =>
  [...screen.getByRole('list', { name: 'Devices' }).querySelectorAll('li')].map((li) =>
    li.textContent?.replace(/\s+/g, ' ').trim(),
  );

describe('IP Scanner', () => {
  it('is a widget titled IP Scanner', () => {
    open(serviceWith(never));

    expect(screen.getByRole('region', { name: 'IP Scanner widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'IP Scanner' })).toBeInTheDocument();
  });

  it('starts on this subnet with the usual ports and scans it', async () => {
    const service = serviceWith(never);
    open(service);
    await waitFor(() => expect(target().value).toBe('192.168.1.0/24'));
    expect(ports().value).toBe('21, 22, 23, 80, 139, 443, 445, 554, 3389, 8080, 9100');
    expect(atOnce().value).toBe('64');

    await userEvent.click(scanButton());

    expect(service.recordedRequests).toContainEqual({
      method: START,
      params: {
        target: '192.168.1.0/24',
        ports: [21, 22, 23, 80, 139, 443, 445, 554, 3389, 8080, 9100],
        concurrency: 64,
      },
    });
    expect(await screen.findByRole('button', { name: 'Stop' })).toBeInTheDocument();
    expect(screen.getByText('Checked 0 of 254 · 0 found')).toBeInTheDocument();
  });

  it('scans typed ranges with the chosen ports and number at once', async () => {
    const service = serviceWith(never);
    open(service);
    await waitFor(() => expect(scanButton()).toBeEnabled());

    await userEvent.clear(target());
    await userEvent.type(target(), '10.0.0.1-50, 2001:db8::/120');
    await userEvent.clear(ports());
    await userEvent.type(ports(), '443, 8000-8002');
    await userEvent.clear(atOnce());
    await userEvent.type(atOnce(), '200');
    await userEvent.click(scanButton());

    expect(service.recordedRequests).toContainEqual({
      method: START,
      params: {
        target: '10.0.0.1-50, 2001:db8::/120',
        ports: [443, 8000, 8001, 8002],
        concurrency: 200,
      },
    });
  });

  it('fills in the subnet of the adapter picked', async () => {
    open(serviceWith(never, [office, lab]));
    const subnet = await screen.findByRole('combobox', { name: 'This subnet' });
    await waitFor(() => expect(subnet).toBeEnabled());

    await userEvent.selectOptions(subnet, 'Lab – 10.20.0.0/16');

    expect(target().value).toBe('10.20.0.0/16');
  });

  it('shows devices as they are found, in address order, with MAC and time', async () => {
    const service = serviceWith(running({ target: '192.168.1.0/24', ports: [], concurrency: 64 }));
    open(service);
    expect(await screen.findByText('No devices found yet.')).toBeInTheDocument();

    service.emit(
      FOUND,
      device({ address: '192.168.1.20', mac: null, response_ms: 14.4, found_by: 'tcp' }),
    );
    service.emit(FOUND, device({ address: '192.168.1.3', response_ms: 0.4 }));
    service.emit(PROGRESS, { checked: 120, total: 254, found: 2 });

    await waitFor(() =>
      expect(rows()).toEqual([
        '192.168.1.3 — 9C-C9-EB-18-5E-9F · — · <1 ms Ports: — · Page: — Ping',
        '192.168.1.20 — — · — · 14 ms Ports: — · Page: — TCP',
      ]),
    );
    expect(screen.getByText('Checked 120 of 254 · 2 found')).toBeInTheDocument();
    expect(screen.getByRole('progressbar', { name: 'Scan progress' })).toHaveAttribute(
      'aria-valuenow',
      '120',
    );
  });

  it('shows hostname, vendor, open ports and web page title', async () => {
    const service = serviceWith({
      ...running({ target: '192.168.1.0/24', ports: [80, 443], concurrency: 64 }),
      devices: [
        device({
          hostname: 'routerlogin.net',
          vendor: 'NETGEAR',
          open_ports: [80, 443],
          web_title: 'NETGEAR Router R7000',
        }),
      ],
    });
    open(service);

    await waitFor(() =>
      expect(rows()).toEqual([
        '192.168.1.1 routerlogin.net 9C-C9-EB-18-5E-9F · NETGEAR · 1.2 ms Ports: 80, 443 · Page: NETGEAR Router R7000 Ping',
      ]),
    );
  });

  it('stops the scan and keeps the devices found', async () => {
    const settings = { target: '10.0.0.0/16', ports: [80], concurrency: 64 };
    const service = serviceWith({ ...running(settings, 65534), devices: [device()] });
    service.respond(STOP, {
      ...running(settings, 65534),
      running: false,
      stopped: true,
      progress: { checked: 300, total: 65534, found: 1 },
      devices: [device()],
    });
    open(service);

    await userEvent.click(await screen.findByRole('button', { name: 'Stop' }));

    expect(service.recordedRequests).toContainEqual({ method: STOP });
    expect(await screen.findByText('Stopped at 300 of 65,534 · 1 found')).toBeInTheDocument();
    expect(rows()).toEqual([
      '192.168.1.1 — 9C-C9-EB-18-5E-9F · — · 1.2 ms Ports: — · Page: — Ping',
    ]);
    expect(screen.queryByRole('progressbar')).not.toBeInTheDocument();
  });

  it('says when a scan is done', async () => {
    const settings = { target: '10.0.0.1-9', ports: [], concurrency: 64 };
    const service = serviceWith(running(settings, 9));
    open(service);
    expect(await screen.findByRole('button', { name: 'Stop' })).toBeInTheDocument();

    service.emit(CHANGED, {
      ...running(settings, 9),
      running: false,
      finished_at: 2,
      progress: { checked: 9, total: 9, found: 0 },
    });

    expect(await screen.findByText('Done · 9 checked · 0 found')).toBeInTheDocument();
    expect(screen.getByText('No devices found.')).toBeInTheDocument();
    expect(scanButton()).toBeInTheDocument();
  });

  it('shows the last scan settings', async () => {
    open(
      serviceWith({
        ...never,
        settings: { target: '172.16.0.0/22', ports: [22, 80, 81, 82, 83, 443], concurrency: 16 },
      }),
    );

    await waitFor(() => expect(target().value).toBe('172.16.0.0/22'));
    expect(ports().value).toBe('22, 80-83, 443');
    expect(atOnce().value).toBe('16');
  });

  it('explains what is wrong before or after asking the service', async () => {
    const service = serviceWith(never);
    service.respond(START, () => {
      throw new ServiceError('invalid_target');
    });
    open(service);
    await waitFor(() => expect(scanButton()).toBeEnabled());

    await userEvent.clear(ports());
    await userEvent.type(ports(), '80, http');
    await userEvent.click(scanButton());
    expect(screen.getByRole('alert')).toHaveTextContent(
      'Ports are numbers from 1 to 65535, like 22, 80, 8000-8010.',
    );
    expect(service.recordedRequests.map((r) => r.method)).not.toContain(START);

    await userEvent.clear(ports());
    await userEvent.type(ports(), '80');
    await userEvent.clear(target());
    await userEvent.type(target(), 'printer');
    await userEvent.click(scanButton());
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Type addresses, ranges or CIDR blocks, like 192.168.1.0/24 or 10.0.0.1-50.',
    );
  });
});
