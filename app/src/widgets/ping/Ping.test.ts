import { describe, expect, it } from 'vitest';
import { screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import {
  ADD,
  CHANGED,
  REMOVE,
  RESULT,
  SET_INTERVAL,
  SET_RUNNING,
  STATE,
  type PingState,
  type PingTarget,
} from './ping';

function target(partial: Partial<PingTarget> = {}): PingTarget {
  return {
    id: 1,
    target: '192.168.50.1',
    address: '192.168.50.1',
    sent: 10,
    received: 10,
    last_ms: 2,
    average_ms: 1.8,
    history: [2, 1, 2, 2, 1, 3, 2, 1, 2, 2],
    started_at: Date.now() - 6 * 60_000,
    ...partial,
  };
}

const empty: PingState = { running: true, interval_ms: 1000, targets: [] };

function serviceWith(state: PingState) {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(STATE, state);
  return service;
}

function open(service: FakeServiceClient) {
  return renderWidgetWindow(tools.ping, 'large', { service });
}

const rows = () =>
  [...screen.getByRole('list', { name: 'Targets' }).querySelectorAll('li')].map((li) =>
    li.textContent?.replace(/\s+/g, ' ').trim(),
  );

describe('Ping', () => {
  it('is a widget titled Ping & Traceroute', () => {
    open(serviceWith(empty));

    expect(screen.getByRole('region', { name: 'Ping and traceroute widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Ping & Traceroute' })).toBeInTheDocument();
  });

  it('adds targets by address or host name', async () => {
    const service = serviceWith(empty);
    service.respond(ADD, ({ target: name }: { target: string }) => ({
      ...empty,
      targets: [target({ target: name, address: '142.250.74.46', sent: 0, received: 0 })],
    }));
    open(service);
    const input = await screen.findByRole('textbox', { name: 'Add target' });
    await waitFor(() => expect(input).toBeEnabled());

    await userEvent.type(input, 'google.com{Enter}');

    expect(service.recordedRequests).toContainEqual({
      method: ADD,
      params: { target: 'google.com' },
    });
    await waitFor(() => expect(rows()).toEqual(['google.com 142.250.74.46 1.8 ms loss –']));
    expect(input).toHaveValue('');
  });

  it('shows each target with its graph, average and loss as replies come', async () => {
    const service = serviceWith({
      ...empty,
      targets: [
        target(),
        target({
          id: 2,
          target: 'raspberrypi',
          address: '192.168.50.104',
          sent: 12,
          received: 8,
          last_ms: null,
          average_ms: 4.4,
        }),
      ],
    });
    open(service);

    await waitFor(() =>
      expect(rows()).toEqual([
        '192.168.50.1 1.8 ms loss 0%',
        'raspberrypi 192.168.50.104 4.4 ms loss 33%',
      ]),
    );
    expect(screen.getByRole('img', { name: 'Latency trend for raspberrypi' })).toBeInTheDocument();

    service.emit(RESULT, target({ sent: 11, received: 10, last_ms: null, average_ms: 1.8 }));

    await waitFor(() => expect(rows()[0]).toBe('192.168.50.1 1.8 ms loss 9%'));
    expect(screen.getByText('23 sent · started 6 min ago')).toBeInTheDocument();
  });

  it('pings every 1 s, 500 ms or 5 s', async () => {
    const service = serviceWith(empty);
    service.respond(SET_INTERVAL, ({ interval_ms }: { interval_ms: number }) => ({
      ...empty,
      interval_ms,
    }));
    open(service);
    const every = await screen.findByRole('combobox', { name: 'Every' });
    await waitFor(() => expect(every).toBeEnabled());

    await userEvent.selectOptions(every, '500 ms');

    expect(service.recordedRequests).toContainEqual({
      method: SET_INTERVAL,
      params: { interval_ms: 500 },
    });
  });

  it('stops all and starts again', async () => {
    const service = serviceWith({ ...empty, targets: [target()] });
    service.respond(SET_RUNNING, ({ running }: { running: boolean }) => ({
      ...empty,
      running,
      targets: [target()],
    }));
    open(service);

    await userEvent.click(await screen.findByRole('button', { name: 'Stop all' }));

    expect(service.recordedRequests).toContainEqual({
      method: SET_RUNNING,
      params: { running: false },
    });
    await userEvent.click(await screen.findByRole('button', { name: 'Start all' }));
    expect(service.recordedRequests).toContainEqual({
      method: SET_RUNNING,
      params: { running: true },
    });
  });

  it('removes a target', async () => {
    const service = serviceWith({ ...empty, targets: [target()] });
    service.respond(REMOVE, empty);
    open(service);

    await userEvent.click(await screen.findByRole('button', { name: 'Remove 192.168.50.1' }));

    expect(service.recordedRequests).toContainEqual({ method: REMOVE, params: { id: 1 } });
    expect(await screen.findByText(/Add an address or host name/)).toBeInTheDocument();
  });

  it('follows targets added elsewhere', async () => {
    const service = serviceWith(empty);
    open(service);
    await screen.findByText(/Add an address or host name/);

    service.emit(CHANGED, { ...empty, targets: [target()] });

    await waitFor(() => expect(rows()).toHaveLength(1));
  });

  it('copies the results', async () => {
    const user = userEvent.setup();
    open(serviceWith({ ...empty, targets: [target({ target: 'gw', sent: 4, received: 3 })] }));

    await user.click(await screen.findByRole('button', { name: 'Copy results' }));

    expect(await navigator.clipboard.readText()).toBe(
      'gw (192.168.50.1): average 1.8 ms, loss 25%, 4 sent',
    );
    expect(screen.getByRole('button', { name: 'Copied' })).toBeInTheDocument();
  });

  it('says when a host name is unknown', async () => {
    const service = serviceWith(empty);
    service.respond(ADD, () => {
      throw new ServiceError('unknown_host');
    });
    open(service);
    const input = await screen.findByRole('textbox', { name: 'Add target' });
    await waitFor(() => expect(input).toBeEnabled());

    await userEvent.type(input, 'nas.lab{Enter}');

    expect(await screen.findByRole('alert')).toHaveTextContent('That host name can’t be found.');
    expect(input).toHaveValue('nas.lab');
    expect(within(document.body).queryByRole('list', { name: 'Targets' })).not.toBeInTheDocument();
  });
});
