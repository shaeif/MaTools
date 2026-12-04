import { describe, expect, it } from 'vitest';
import { screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import { STATE, type PingState } from './ping';
import { TRACE_CHANGED, TRACE_START, TRACE_STATE, TRACE_STOP, type TraceState } from './trace';

const idle: TraceState = {
  running: false,
  target: null,
  address: null,
  max_hops: 30,
  hops: [],
  reached: false,
};

const done: TraceState = {
  running: false,
  target: 'google.com',
  address: '142.250.74.46',
  max_hops: 30,
  hops: [
    { ttl: 1, address: '192.168.50.1', name: 'gateway', time_ms: 1.2 },
    { ttl: 2, address: null, name: null, time_ms: null },
    { ttl: 3, address: '142.250.74.46', name: 'fra16s52-in-f14.1e100.net', time_ms: 14 },
  ],
  reached: true,
};

function serviceWith(trace: TraceState) {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(STATE, { running: true, interval_ms: 1000, targets: [] } as PingState);
  service.respond(TRACE_STATE, trace);
  return service;
}

async function openTraceroute(service: FakeServiceClient) {
  renderWidgetWindow(tools.ping, 'large', { service });
  await userEvent.click(screen.getByRole('tab', { name: 'Traceroute' }));
}

const hops = () =>
  [...screen.getByRole('list', { name: 'Hops' }).querySelectorAll('li')].map((li) =>
    li.textContent?.replace(/\s+/g, ' ').trim(),
  );

describe('Traceroute', () => {
  it('is the second tab of the Ping widget', async () => {
    await openTraceroute(serviceWith(idle));

    expect(screen.getByRole('tab', { name: 'Traceroute' })).toHaveAttribute(
      'aria-selected',
      'true',
    );
    expect(screen.getByRole('textbox', { name: 'Trace to' })).toBeInTheDocument();
  });

  it('traces a host with the chosen hop limit', async () => {
    const service = serviceWith(idle);
    service.respond(TRACE_START, ({ target, max_hops }: { target: string; max_hops: number }) => ({
      ...idle,
      running: true,
      target,
      address: '142.250.74.46',
      max_hops,
    }));
    await openTraceroute(service);
    const input = screen.getByRole('textbox', { name: 'Trace to' });
    await waitFor(() => expect(input).toBeEnabled());

    await userEvent.type(input, 'google.com');
    await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Max hops' }), '15');
    await userEvent.click(screen.getByRole('button', { name: 'Trace' }));

    expect(service.recordedRequests).toContainEqual({
      method: TRACE_START,
      params: { target: 'google.com', max_hops: 15 },
    });
    expect(await screen.findByRole('button', { name: 'Stop' })).toBeInTheDocument();
    expect(screen.getAllByText('Tracing…').length).toBeGreaterThan(0);
  });

  it('lists each hop with its address, name and time as they arrive', async () => {
    const service = serviceWith({ ...done, running: true, hops: [], reached: false });
    await openTraceroute(service);

    service.emit(TRACE_CHANGED, { ...done, running: true, hops: done.hops.slice(0, 1) });
    await waitFor(() => expect(hops()).toEqual(['1 192.168.50.1 gateway 1.2 ms']));

    service.emit(TRACE_CHANGED, done);
    await waitFor(() =>
      expect(hops()).toEqual([
        '1 192.168.50.1 gateway 1.2 ms',
        '2 * no reply –',
        '3 142.250.74.46 fra16s52-in-f14.1e100.net 14 ms',
      ]),
    );
    expect(screen.getByText('Reached in 3 hops')).toBeInTheDocument();
  });

  it('says when the target was not reached', async () => {
    await openTraceroute(
      serviceWith({ ...done, max_hops: 3, reached: false, hops: done.hops.slice(0, 3) }),
    );

    expect(await screen.findByText('Not reached in 3 hops')).toBeInTheDocument();
  });

  it('stops a running trace', async () => {
    const service = serviceWith({ ...done, running: true, reached: false });
    service.respond(TRACE_STOP, { ...done, reached: false });
    await openTraceroute(service);

    await userEvent.click(await screen.findByRole('button', { name: 'Stop' }));

    expect(service.recordedRequests).toContainEqual({ method: TRACE_STOP });
    expect(await screen.findByText('Stopped after 3 hops')).toBeInTheDocument();
  });

  it('copies the trace', async () => {
    const user = userEvent.setup();
    renderWidgetWindow(tools.ping, 'large', { service: serviceWith(done) });
    await user.click(screen.getByRole('tab', { name: 'Traceroute' }));

    await user.click(await screen.findByRole('button', { name: 'Copy' }));

    expect(await navigator.clipboard.readText()).toBe(
      [
        'Traceroute to google.com (142.250.74.46)',
        '1  192.168.50.1 gateway  1.2 ms',
        '2  *  no reply',
        '3  142.250.74.46 fra16s52-in-f14.1e100.net  14 ms',
      ].join('\n'),
    );
  });

  it('says when a host name is unknown', async () => {
    const service = serviceWith(idle);
    service.respond(TRACE_START, () => {
      throw new ServiceError('unknown_host');
    });
    await openTraceroute(service);
    const input = screen.getByRole('textbox', { name: 'Trace to' });
    await waitFor(() => expect(input).toBeEnabled());

    await userEvent.type(input, 'nas.lab{Enter}');

    expect(await screen.findByRole('alert')).toHaveTextContent('That host name can’t be found.');
  });
});
