import { describe, expect, it } from 'vitest';
import { screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { FakeWidgetWindow } from '../../lib/window/fake-window';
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
  unanswered: [],
  unanswered_capped: false,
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
    other_macs: [],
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

function open(service: FakeServiceClient, window?: FakeWidgetWindow) {
  return renderWidgetWindow(tools.scanner, 'large', { service, window });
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

  describe('results', () => {
    const finished: ScanState = {
      ...never,
      settings: { target: '10.0.0.1-6', ports: [80, 443], concurrency: 64 },
      progress: { checked: 6, total: 6, found: 3 },
      started_at: 1,
      finished_at: 2,
      devices: [
        device({
          address: '10.0.0.1',
          hostname: 'gw.lab',
          vendor: 'NETGEAR',
          open_ports: [80, 443],
          web_title: 'Router, "R7000"',
        }),
        device({ address: '10.0.0.4', mac: 'EE-6A-A2-57-6D-4A', response_ms: 3 }),
        device({
          address: '10.0.0.5',
          mac: '00-11-22-33-44-55',
          vendor: 'Cimsys Inc',
          hostname: 'cam-1',
          other_macs: ['00-11-22-99-99-99'],
        }),
      ],
      unanswered: ['10.0.0.2', '10.0.0.3', '10.0.0.6'],
    };
    const addresses = () => rows().map((row) => row?.split(' ')[0]);
    const check = (name: string) => userEvent.click(screen.getByRole('checkbox', { name }));

    it('shows alive devices only, or every address checked', async () => {
      open(serviceWith(finished));
      await waitFor(() => expect(addresses()).toEqual(['10.0.0.1', '10.0.0.4', '10.0.0.5']));
      expect(screen.getByRole('checkbox', { name: 'Alive only' })).toBeChecked();

      await check('Alive only');

      expect(addresses()).toEqual([
        '10.0.0.1',
        '10.0.0.2',
        '10.0.0.3',
        '10.0.0.4',
        '10.0.0.5',
        '10.0.0.6',
      ]);
      expect(rows()[1]).toBe('10.0.0.2 No answer');
    });

    it('filters devices with open ports or an unknown vendor', async () => {
      open(serviceWith(finished));
      await waitFor(() => expect(addresses()).toHaveLength(3));

      await check('Has open ports');
      expect(addresses()).toEqual(['10.0.0.1']);

      await check('Has open ports');
      await check('Unknown vendor');
      expect(addresses()).toEqual(['10.0.0.4']);
    });

    it('searches every column', async () => {
      open(serviceWith(finished));
      await waitFor(() => expect(addresses()).toHaveLength(3));
      const search = screen.getByRole('searchbox', { name: 'Search' });

      await userEvent.type(search, 'cam');
      expect(addresses()).toEqual(['10.0.0.5']);

      await userEvent.clear(search);
      await userEvent.type(search, 'r7000');
      expect(addresses()).toEqual(['10.0.0.1']);

      await userEvent.clear(search);
      await userEvent.type(search, 'nothing like it');
      expect(screen.getByText('Nothing matches the filters.')).toBeInTheDocument();
    });

    it('flags an address answered by two MACs', async () => {
      open(serviceWith(finished));

      expect(
        await screen.findByText('IP conflict: also answered by 00-11-22-99-99-99'),
      ).toBeInTheDocument();
    });

    it('exports the visible rows and columns to CSV', async () => {
      const window = new FakeWidgetWindow();
      open(serviceWith(finished), window);
      await waitFor(() => expect(addresses()).toHaveLength(3));
      await check('Alive only');
      await userEvent.type(screen.getByRole('searchbox', { name: 'Search' }), '10.0.0.');

      await userEvent.click(screen.getByRole('button', { name: 'Export CSV' }));

      expect(window.recordedSaves).toHaveLength(1);
      const [saved] = window.recordedSaves;
      expect(saved.name).toMatch(/^ip-scan-\d{4}-\d{2}-\d{2}-\d{4}\.csv$/);
      expect(saved.extension).toBe('csv');
      expect(saved.contents.split('\r\n')).toEqual([
        '\ufeffAddress,Hostname,MAC,Vendor,Response (ms),Found by,Open ports,Web page title,IP conflict',
        '10.0.0.1,gw.lab,9C-C9-EB-18-5E-9F,NETGEAR,1.2,Ping,80 443,"Router, ""R7000""",',
        '10.0.0.2,,,,,No answer,,,',
        '10.0.0.3,,,,,No answer,,,',
        '10.0.0.4,,EE-6A-A2-57-6D-4A,,3,Ping,,,',
        '10.0.0.5,cam-1,00-11-22-33-44-55,Cimsys Inc,1.2,Ping,,,Also answered by 00-11-22-99-99-99',
        '10.0.0.6,,,,,No answer,,,',
        '',
      ]);
      expect(await screen.findByRole('status')).toHaveTextContent(
        'Saved to C:\\Users\\tech\\Documents\\saved.csv',
      );
    });

    it('defuses a formula that begins like a number', async () => {
      const window = new FakeWidgetWindow();
      open(
        serviceWith({ ...finished, devices: [device({ web_title: "-2+3+cmd|' /C calc'!A0" })] }),
        window,
      );
      await waitFor(() => expect(addresses()).toHaveLength(1));

      await userEvent.click(screen.getByRole('button', { name: 'Export CSV' }));

      expect(window.recordedSaves[0].contents).toContain(",'-2+3+cmd|' /C calc'!A0,");
    });

    it('defuses text a spreadsheet would run as a formula', async () => {
      const window = new FakeWidgetWindow();
      open(
        serviceWith({ ...finished, devices: [device({ web_title: '=HYPERLINK("x")' })] }),
        window,
      );
      await waitFor(() => expect(addresses()).toHaveLength(1));

      await userEvent.click(screen.getByRole('button', { name: 'Export CSV' }));

      expect(window.recordedSaves[0].contents).toContain(`,"'=HYPERLINK(""x"")",`);
    });
  });
});
