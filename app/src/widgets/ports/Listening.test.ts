import { describe, expect, it } from 'vitest';
import { screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import { LISTENING, STATE, type ListeningPort } from './ports';

function port(partial: Partial<ListeningPort>): ListeningPort {
  return {
    protocol: 'tcp',
    address: '0.0.0.0',
    port: 135,
    pid: 1100,
    program: 'svchost.exe',
    services: ['Remote Procedure Call (RPC)'],
    ...partial,
  };
}

const ports: ListeningPort[] = [
  port({}),
  port({ port: 445, pid: 4, program: 'System', services: [] }),
  port({ protocol: 'udp', port: 514, pid: 900, program: 'matools-service.exe', services: [] }),
  port({ protocol: 'udp', port: 5353, pid: 2400, program: null, services: [] }),
];

function serviceWith(listening: ListeningPort[] | (() => never)) {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(STATE, {
    running: false,
    host: null,
    address: null,
    protocol: 'tcp',
    ports: [],
    results: [],
  });
  service.respond(LISTENING, typeof listening === 'function' ? listening : { ports: listening });
  return service;
}

async function openListening(service: FakeServiceClient) {
  renderWidgetWindow(tools.ports, 'large', { service });
  await userEvent.click(screen.getByRole('tab', { name: 'Listening on this PC' }));
}

const rows = () =>
  [...screen.getByRole('list', { name: 'Listening ports' }).querySelectorAll('li')].map((li) =>
    li.textContent?.replace(/\s+/g, ' ').trim(),
  );

describe('Port Check: listening on this PC', () => {
  it('lists each port with protocol, address and owning program', async () => {
    await openListening(serviceWith(ports));

    await waitFor(() =>
      expect(rows()).toEqual([
        '135 TCP 0.0.0.0 svchost · Remote Procedure Call (RPC)',
        '445 TCP 0.0.0.0 System',
        '514 UDP 0.0.0.0 matools-service',
        '5353 UDP 0.0.0.0 PID 2400',
      ]),
    );
    expect(screen.getByText('4 listening ports')).toBeInTheDocument();
  });

  it('filters by port, program and protocol', async () => {
    await openListening(serviceWith(ports));
    const filter = await screen.findByRole('searchbox', { name: 'Filter' });

    await userEvent.type(filter, '44');
    await waitFor(() => expect(rows()).toEqual(['445 TCP 0.0.0.0 System']));

    await userEvent.clear(filter);
    await userEvent.type(filter, 'rpc');
    await waitFor(() => expect(rows()).toHaveLength(1));

    await userEvent.clear(filter);
    await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Show' }), 'UDP');
    await waitFor(() => expect(rows()).toHaveLength(2));
    expect(screen.getByText('2 of 4 listening ports')).toBeInTheDocument();
  });

  it('refreshes on demand', async () => {
    const service = serviceWith(ports.slice(0, 1));
    await openListening(service);
    await waitFor(() => expect(rows()).toHaveLength(1));

    service.respond(LISTENING, { ports });
    await userEvent.click(screen.getByRole('button', { name: 'Refresh' }));

    await waitFor(() => expect(rows()).toHaveLength(4));
  });

  it('says when the ports cannot be read', async () => {
    await openListening(
      serviceWith(() => {
        throw new ServiceError('unavailable');
      }),
    );

    expect(await screen.findByRole('alert')).toHaveTextContent('could not be read');
  });
});
