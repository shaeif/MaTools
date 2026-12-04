import { describe, expect, it } from 'vitest';
import { screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import {
  CHANGED,
  CHECK,
  STATE,
  STOP,
  type PortCheckState,
  type PortResult,
  type Transport,
} from './ports';

const never: PortCheckState = {
  running: false,
  host: null,
  address: null,
  protocol: 'tcp',
  ports: [],
  results: [],
};

const results: PortResult[] = [
  { port: 80, status: 'open', service: 'HTTP', title: 'Router login', time_ms: 3 },
  { port: 443, status: 'open', service: 'HTTPS', title: null, time_ms: 4 },
  { port: 3389, status: 'closed', service: 'Remote Desktop', title: null, time_ms: null },
  { port: 8080, status: 'filtered', service: 'HTTP alternate', title: null, time_ms: null },
];

const done: PortCheckState = {
  running: false,
  host: '192.168.50.2',
  address: '192.168.50.2',
  protocol: 'tcp',
  ports: [80, 443, 3389, 8080],
  results,
};

function serviceWith(state: PortCheckState) {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(STATE, state);
  return service;
}

function open(service: FakeServiceClient) {
  return renderWidgetWindow(tools.ports, 'large', { service });
}

const rows = () =>
  [...screen.getByRole('list', { name: 'Ports checked' }).querySelectorAll('li')].map((li) =>
    li.textContent?.replace(/\s+/g, ' ').trim(),
  );

describe('Port Check', () => {
  it('is a widget titled Port Check', () => {
    open(serviceWith(never));

    expect(screen.getByRole('region', { name: 'Port checker widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Port Check' })).toBeInTheDocument();
  });

  it('checks the typed ports and ranges over TCP or UDP', async () => {
    const service = serviceWith(never);
    service.respond(
      CHECK,
      ({ host, ports, protocol }: { host: string; ports: number[]; protocol: Transport }) => ({
        ...never,
        running: true,
        host,
        address: host,
        protocol,
        ports,
      }),
    );
    open(service);
    const host = await screen.findByRole('textbox', { name: 'Host' });
    await waitFor(() => expect(host).toBeEnabled());

    await userEvent.type(host, '192.168.50.2');
    await userEvent.type(screen.getByRole('textbox', { name: 'Ports' }), '53, 67-69');
    await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Protocol' }), 'UDP');
    await userEvent.click(screen.getByRole('button', { name: 'Check' }));

    expect(service.recordedRequests).toContainEqual({
      method: CHECK,
      params: { host: '192.168.50.2', ports: [53, 67, 68, 69], protocol: 'udp' },
    });
    expect(await screen.findByRole('button', { name: 'Stop' })).toBeInTheDocument();
    expect(screen.getByText('Checking… 0 of 4')).toBeInTheDocument();
  });

  it('tells open, closed and filtered apart, with what each port is', async () => {
    open(serviceWith(done));

    await waitFor(() =>
      expect(rows()).toEqual([
        '80 Open HTTP · “Router login”',
        '443 Open HTTPS',
        '3389 Closed Remote Desktop · connection refused',
        '8080 Filtered HTTP alternate · no reply in 2 s',
      ]),
    );
    expect(screen.getByText('4 ports checked · 2 open')).toBeInTheDocument();
  });

  it('says what UDP answers mean', async () => {
    open(
      serviceWith({
        ...done,
        protocol: 'udp',
        ports: [53, 69, 514],
        results: [
          { port: 53, status: 'open', service: 'DNS', title: null, time_ms: 2 },
          { port: 69, status: 'closed', service: 'TFTP', title: null, time_ms: null },
          { port: 514, status: 'filtered', service: 'Syslog', title: null, time_ms: null },
        ],
      }),
    );

    await waitFor(() =>
      expect(rows()).toEqual([
        '53 Open DNS · answered',
        '69 Closed TFTP · port unreachable',
        '514 Filtered Syslog · no reply in 2 s: open or filtered',
      ]),
    );
  });

  it('shows results as they come in', async () => {
    const service = serviceWith({ ...done, running: true, results: [] });
    open(service);
    await screen.findByText('Checking…');

    service.emit(CHANGED, { ...done, running: true, results: results.slice(0, 1) });

    await waitFor(() => expect(rows()).toEqual(['80 Open HTTP · “Router login”']));
    expect(screen.getByText('Checking… 1 of 4')).toBeInTheDocument();
  });

  it('adds common port groups in one click', async () => {
    const service = serviceWith(never);
    open(service);
    const ports = await screen.findByRole('textbox', { name: 'Ports' });
    await waitFor(() => expect(ports).toBeEnabled());

    await userEvent.click(screen.getByRole('button', { name: 'Add Web ports 80, 443' }));
    await userEvent.click(screen.getByRole('button', { name: 'Add Remote ports 22, 3389' }));
    await userEvent.click(screen.getByRole('button', { name: 'Add Web ports 80, 443' }));

    expect(ports).toHaveValue('80, 443, 22, 3389');
  });

  it('stops a running check and keeps what it found', async () => {
    const service = serviceWith({ ...done, running: true, results: results.slice(0, 2) });
    service.respond(STOP, { ...done, results: results.slice(0, 2) });
    open(service);

    await userEvent.click(await screen.findByRole('button', { name: 'Stop' }));

    expect(service.recordedRequests).toContainEqual({ method: STOP });
    expect(await screen.findByText('Stopped at 2 of 4 · 2 open')).toBeInTheDocument();
  });

  it('explains what is wrong before or after asking the service', async () => {
    const service = serviceWith(never);
    service.respond(CHECK, () => {
      throw new ServiceError('unknown_host');
    });
    open(service);
    const host = await screen.findByRole('textbox', { name: 'Host' });
    await waitFor(() => expect(host).toBeEnabled());
    await userEvent.type(host, 'nas.lab');

    await userEvent.type(screen.getByRole('textbox', { name: 'Ports' }), '80-x{Enter}');
    expect(await screen.findByRole('alert')).toHaveTextContent('Ports are numbers');

    await userEvent.clear(screen.getByRole('textbox', { name: 'Ports' }));
    await userEvent.type(screen.getByRole('textbox', { name: 'Ports' }), '80{Enter}');
    await waitFor(() =>
      expect(screen.getByRole('alert')).toHaveTextContent('That host name can’t be found.'),
    );
  });
});
