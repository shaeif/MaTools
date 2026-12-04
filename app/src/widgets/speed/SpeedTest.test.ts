import { describe, expect, it } from 'vitest';
import { screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import { CHANGED, RUN, STATE, STOP, speed, type Test, type TestRequest } from './speed';

const request: TestRequest = {
  server: '192.168.50.104',
  port: 5201,
  protocol: 'tcp',
  seconds: 10,
  streams: 4,
  reverse: false,
};

const done: Test = {
  request,
  status: 'done',
  per_second: [912e6, 938e6, 941e6, 944e6, 939e6, 942e6, 940e6, 943e6, 941e6, 945e6],
  average_bps: 941e6,
  sent_bytes: 1_100_000_000,
  retransmits: 12,
  lost_percent: null,
  jitter_ms: null,
  error: null,
};

const starting = (r: TestRequest): Test => ({
  ...done,
  request: r,
  status: 'connecting',
  per_second: [],
  average_bps: null,
  sent_bytes: null,
  retransmits: null,
});

function open(test: Test | null = null) {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(STATE, {
    test,
    server: { running: false, port: 5201, tests: [], error: null },
  });
  service.respond(RUN, (params: unknown) => ({ test: starting(params as TestRequest) }));
  renderWidgetWindow(tools['speed-test'], 'large', { service });
  return service;
}

const runs = (service: FakeServiceClient) =>
  service.recordedRequests.filter((r) => r.method === RUN);

describe('Speed Test: test to a server', () => {
  it('is a widget titled Speed Test (iperf3)', () => {
    open();

    expect(screen.getByRole('region', { name: 'Speed Test widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Speed Test (iperf3)' })).toBeInTheDocument();
  });

  it('passes the test settings to the service', async () => {
    const user = userEvent.setup();
    const service = open();

    await user.type(screen.getByLabelText('Server'), '192.168.50.104');
    await user.clear(screen.getByLabelText('Port'));
    await user.type(screen.getByLabelText('Port'), '5202');
    await user.selectOptions(screen.getByLabelText('Protocol'), 'UDP');
    await user.selectOptions(screen.getByLabelText('Time'), '30 s');
    await user.selectOptions(screen.getByLabelText('Streams'), '8');
    await user.click(screen.getByRole('button', { name: 'Reverse: server sends to me' }));
    await user.click(screen.getByRole('button', { name: 'Run' }));

    expect(runs(service)[0].params).toEqual({
      server: '192.168.50.104',
      port: 5202,
      protocol: 'udp',
      seconds: 30,
      streams: 8,
      reverse: true,
    });
    expect(await screen.findByText('Connecting…')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Stop' })).toBeInTheDocument();
  });

  it('follows the test second by second, then shows the average and retransmits', async () => {
    const user = userEvent.setup();
    const service = open();
    await user.type(screen.getByLabelText('Server'), '192.168.50.104');
    await user.click(screen.getByRole('button', { name: 'Run' }));

    service.emit(CHANGED, {
      test: { ...starting(request), status: 'running', per_second: [912e6, 938e6] },
    });
    expect(await screen.findByText('938')).toBeInTheDocument();
    expect(screen.getByText('Mbit/s now')).toBeInTheDocument();
    expect(screen.getByText('Running')).toBeInTheDocument();

    service.emit(CHANGED, { test: done });

    expect(await screen.findByText('941')).toBeInTheDocument();
    expect(screen.getByText('Mbit/s average')).toBeInTheDocument();
    expect(screen.getByText('Done')).toBeInTheDocument();
    expect(screen.getByText('Sent 1.10 GB')).toBeInTheDocument();
    expect(screen.getByText('Retransmits 12')).toBeInTheDocument();
    expect(screen.getByText('4 streams')).toBeInTheDocument();
    expect(
      screen.getByRole('img', { name: 'Throughput per second: 10 seconds, fastest 945 Mbit/s' }),
    ).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Run again' })).toBeInTheDocument();
  });

  it('shows an unreachable server inline', async () => {
    open({
      ...starting(request),
      status: 'failed',
      error: 'unable to connect to server - server may not be running: Connection refused',
    });

    expect(
      await screen.findByText(
        'unable to connect to server - server may not be running: Connection refused',
      ),
    ).toBeInTheDocument();
    expect(screen.getByText('Failed')).toBeInTheDocument();
  });

  it('starts from the latest test’s settings', async () => {
    open({ ...done, request: { ...request, protocol: 'udp', streams: 8 } });

    await waitFor(() => expect(screen.getByLabelText('Server')).toHaveValue('192.168.50.104'));
    expect(screen.getByLabelText('Protocol')).toHaveDisplayValue('UDP');
    expect(screen.getByLabelText('Streams')).toHaveDisplayValue('8');
  });

  it('says when iperf3 is missing', async () => {
    const user = userEvent.setup();
    const service = open();
    service.respond(RUN, () => {
      throw new ServiceError('iperf_missing');
    });

    await user.type(screen.getByLabelText('Server'), '10.0.0.9');
    await user.click(screen.getByRole('button', { name: 'Run' }));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'iperf3 is missing from this MaTools installation. Reinstall MaTools.',
    );
  });

  it('needs a server first', async () => {
    const service = open();

    await userEvent.click(screen.getByRole('button', { name: 'Run' }));

    expect(screen.getByRole('alert')).toHaveTextContent('Enter the iperf3 server’s address.');
    expect(runs(service)).toHaveLength(0);
  });

  it('stops a running test', async () => {
    const service = open({ ...starting(request), status: 'running', per_second: [9e8] });
    service.respond(STOP, { test: { ...starting(request), status: 'stopped', per_second: [9e8] } });

    await userEvent.click(await screen.findByRole('button', { name: 'Stop' }));

    expect(await screen.findByText('Stopped')).toBeInTheDocument();
  });

  it('copies the result', async () => {
    const user = userEvent.setup();
    open(done);

    await user.click(await screen.findByRole('button', { name: 'Copy result' }));

    expect(await navigator.clipboard.readText()).toBe(
      'iperf3 to 192.168.50.104:5201 (TCP, 10 s, 4 streams), 941 Mbit/s average, Sent 1.10 GB, Retransmits 12',
    );
  });
});

describe('speeds', () => {
  it('are written in Mbit/s or Gbit/s', () => {
    expect(speed(941e6)).toEqual({ value: '941', unit: 'Mbit/s' });
    expect(speed(2.31e9)).toEqual({ value: '2.31', unit: 'Gbit/s' });
    expect(speed(54.3e6)).toEqual({ value: '54.3', unit: 'Mbit/s' });
    expect(speed(640e3)).toEqual({ value: '640', unit: 'kbit/s' });
  });
});
