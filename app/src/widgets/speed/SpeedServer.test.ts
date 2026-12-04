import { afterEach, describe, expect, it, vi } from 'vitest';
import { screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import type { Adapter } from '../ip-config/adapters';
import { CHANGED, SERVER_START, SERVER_STOP, STATE, type ServerState } from './speed';

const NOW = Date.UTC(2026, 11, 4, 12, 0, 0);

const stopped: ServerState = { running: false, port: 5201, tests: [], error: null };

const running: ServerState = {
  running: true,
  port: 5201,
  tests: [
    {
      from: '192.168.50.101',
      at_ms: NOW - 2 * 60_000,
      protocol: 'tcp',
      seconds: 10,
      reverse: false,
      bits_per_second: 936e6,
    },
    {
      from: '192.168.50.150',
      at_ms: NOW - 60 * 60_000,
      protocol: 'tcp',
      seconds: 30,
      reverse: false,
      bits_per_second: 2.31e9,
    },
  ],
  error: null,
};

const ethernet: Adapter = {
  id: 'eth',
  name: 'Ethernet',
  description: 'Intel(R) Ethernet',
  connected: true,
  speed_bps: 1e9,
  mac: null,
  dhcp: false,
  addresses: [{ address: '192.168.50.1', prefix: 24 }],
  gateway: '192.168.50.254',
  dns: [],
  dns_automatic: false,
};

async function open(server: ServerState = stopped) {
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(NOW);
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(STATE, { test: null, server });
  service.respond('ip_config.adapters', { adapters: [ethernet] });
  service.respond(SERVER_START, (params: unknown) => ({
    test: null,
    server: { ...running, port: (params as { port: number }).port, tests: [] },
  }));
  service.respond(SERVER_STOP, { test: null, server: { ...running, running: false } });
  renderWidgetWindow(tools['speed-test'], 'large', { service });
  const user = userEvent.setup();
  await user.click(screen.getByRole('tab', { name: 'Be the server' }));
  return { service, user };
}

const toggle = () => screen.getByRole('button', { name: /Server running/ });

afterEach(() => vi.useRealTimers());

describe('Speed Test: be the server', () => {
  it('has the two tabs of the design', () => {
    const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
    service.respond(STATE, { test: null, server: stopped });
    renderWidgetWindow(tools['speed-test'], 'large', { service });

    expect(screen.getAllByRole('tab').map((tab) => tab.textContent)).toEqual([
      'Test to a server',
      'Be the server',
    ]);
    expect(screen.getByRole('tab', { name: 'Test to a server' })).toHaveAttribute(
      'aria-selected',
      'true',
    );
  });

  it('starts the server on the chosen port', async () => {
    const { service, user } = await open();
    await waitFor(() => expect(toggle()).toBeEnabled());

    await user.clear(screen.getByLabelText('Port'));
    await user.type(screen.getByLabelText('Port'), '5301');
    await user.click(toggle());

    expect(service.recordedRequests.find((r) => r.method === SERVER_START)?.params).toEqual({
      port: 5301,
    });
    await waitFor(() => expect(toggle()).toHaveAttribute('aria-pressed', 'true'));
    expect(toggle()).toHaveTextContent('Listening on TCP 5301 · all interfaces');
    expect(screen.getByLabelText('Port')).toBeDisabled();
  });

  it('stops a running server', async () => {
    const { service, user } = await open(running);
    await waitFor(() => expect(toggle()).toHaveAttribute('aria-pressed', 'true'));

    await user.click(toggle());

    expect(service.recordedRequests.some((r) => r.method === SERVER_STOP)).toBe(true);
    await waitFor(() => expect(toggle()).toHaveAttribute('aria-pressed', 'false'));
  });

  it('lists recent tests from other PCs, newest first', async () => {
    await open(running);

    const list = await screen.findByRole('list', { name: 'Recent tests from other PCs' });
    await waitFor(() => expect(within(list).getAllByRole('listitem')).toHaveLength(2));
    const [first, second] = within(list).getAllByRole('listitem');
    expect(first).toHaveTextContent('192.168.50.101');
    expect(first).toHaveTextContent('2 min ago · TCP 10 s');
    expect(first).toHaveTextContent('936 Mbit/s');
    expect(second).toHaveTextContent('1 h ago · TCP 30 s');
    expect(second).toHaveTextContent('2.31 Gbit/s');
  });

  it('shows new tests as the service reports them', async () => {
    const { service } = await open(running);
    const list = await screen.findByRole('list', { name: 'Recent tests from other PCs' });

    service.emit(CHANGED, {
      test: null,
      server: {
        ...running,
        tests: [{ ...running.tests[0], from: '192.168.50.77', at_ms: NOW }, ...running.tests],
      },
    });

    await waitFor(() => expect(within(list).getAllByRole('listitem')).toHaveLength(3));
    expect(within(list).getAllByRole('listitem')[0]).toHaveTextContent('192.168.50.77');
    expect(within(list).getAllByRole('listitem')[0]).toHaveTextContent('just now');
  });

  it('tells other PCs the command to run against this PC', async () => {
    await open();

    expect(await screen.findByText('Other PCs run: iperf3 -c 192.168.50.1')).toBeInTheDocument();
  });

  it('says why the server could not start', async () => {
    const { service, user } = await open();
    service.respond(SERVER_START, () => {
      throw new ServiceError('iperf_missing', 'not found');
    });
    await waitFor(() => expect(toggle()).toBeEnabled());

    await user.click(toggle());

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'iperf3 is missing from this MaTools installation. Reinstall MaTools.',
    );
    expect(toggle()).toHaveAttribute('aria-pressed', 'false');
  });

  it('says why a server stopped by itself', async () => {
    await open({
      ...stopped,
      error: 'unable to start listener for connections: Address already in use',
    });

    expect(await screen.findByRole('alert')).toHaveTextContent('Address already in use');
  });
});
