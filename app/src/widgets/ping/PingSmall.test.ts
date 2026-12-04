import { describe, expect, it } from 'vitest';
import { screen, waitFor } from '@testing-library/svelte';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import { CHANGED, RESULT, STATE, type PingState, type PingTarget } from './ping';

const cloudflare: PingTarget = {
  id: 1,
  target: 'Cloudflare DNS',
  address: '1.1.1.1',
  sent: 12,
  received: 12,
  last_ms: 14,
  average_ms: 14.6,
  history: [14, 13, 15, 22, 14, 13, 14, 16, 13, 14, 15, 14],
  started_at: Date.now() - 60_000,
};

const pinging: PingState = { running: true, interval_ms: 1000, targets: [cloudflare] };

function serviceWith(state: PingState) {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(STATE, state);
  return service;
}

describe('Ping: small widget', () => {
  it('shows the first target’s latest time, address, loss and trend', async () => {
    renderWidgetWindow(tools.ping, 'small', { service: serviceWith(pinging) });

    expect(await screen.findByText('14 ms')).toBeInTheDocument();
    expect(screen.getByText('Cloudflare DNS')).toBeInTheDocument();
    expect(screen.getByText('1.1.1.1')).toBeInTheDocument();
    expect(screen.getByText('loss 0%')).toBeInTheDocument();
    expect(
      screen.getByRole('img', { name: 'Latency trend for Cloudflare DNS' }),
    ).toBeInTheDocument();
  });

  it('updates live as replies come', async () => {
    const service = serviceWith(pinging);
    renderWidgetWindow(tools.ping, 'small', { service });
    await screen.findByText('14 ms');

    service.emit(RESULT, { ...cloudflare, sent: 13, last_ms: null, history: [14, null] });

    expect(await screen.findByText('–')).toBeInTheDocument();
    expect(screen.getByText('loss 8%')).toBeInTheDocument();
  });

  it('stays in step with the large widget’s targets', async () => {
    const service = serviceWith(pinging);
    renderWidgetWindow(tools.ping, 'small', { service });
    await screen.findByText('Cloudflare DNS');

    service.emit(CHANGED, {
      ...pinging,
      targets: [{ ...cloudflare, id: 2, target: 'gateway', address: '192.168.1.1', last_ms: 1.2 }],
    });

    await waitFor(() => expect(screen.getByText('gateway')).toBeInTheDocument());
    expect(screen.getByText('1.2 ms')).toBeInTheDocument();
  });

  it('says when pinging is paused', async () => {
    renderWidgetWindow(tools.ping, 'small', {
      service: serviceWith({ ...pinging, running: false }),
    });

    expect(await screen.findByText('Paused')).toBeInTheDocument();
  });

  it('says where to add a target when there is none', async () => {
    renderWidgetWindow(tools.ping, 'small', {
      service: serviceWith({ ...pinging, targets: [] }),
    });

    expect(await screen.findByText(/Add one in the large Ping widget/)).toBeInTheDocument();
  });
});
