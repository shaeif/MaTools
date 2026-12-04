import { describe, expect, it } from 'vitest';
import { screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import { FIX } from '../quick/quick';
import { LOOKUP, type LookupReply, type ServerAnswer } from './dns';

const internal: LookupReply = {
  query: 'intranet.lab.local',
  record_type: 'A',
  answers: [
    {
      server: '192.168.50.1',
      system: true,
      status: 'answer',
      records: [{ record_type: 'A', value: '192.168.50.20', ttl: 300 }],
      time_ms: 3.2,
      detail: null,
    },
    {
      server: '1.1.1.1',
      system: false,
      status: 'no_such_name',
      records: [],
      time_ms: 12.4,
      detail: null,
    },
    {
      server: '8.8.8.8',
      system: false,
      status: 'no_such_name',
      records: [],
      time_ms: 18,
      detail: null,
    },
  ],
};

function connected() {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(LOOKUP, internal);
  return service;
}

function open(service: FakeServiceClient) {
  return renderWidgetWindow(tools.dns, 'large', { service });
}

const answers = () =>
  [...screen.getByRole('list', { name: 'Answers' }).querySelectorAll('li')].map((li) =>
    [...li.querySelectorAll('span')].map((s) => s.textContent).filter(Boolean),
  );

async function lookUp(name: string) {
  await userEvent.type(screen.getByRole('textbox', { name: 'Name or IP' }), name);
  await userEvent.click(screen.getByRole('button', { name: 'Look up' }));
}

describe('DNS Lookup', () => {
  it('is a widget titled DNS Lookup', () => {
    open(connected());

    expect(screen.getByRole('region', { name: 'DNS Lookup widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'DNS Lookup' })).toBeInTheDocument();
  });

  it('asks the system server and two public ones for an A record by default', async () => {
    const service = connected();
    open(service);

    await lookUp('intranet.lab.local');

    expect(service.recordedRequests.filter((r) => r.method === LOOKUP)).toEqual([
      {
        method: LOOKUP,
        params: {
          name: 'intranet.lab.local',
          record_type: 'A',
          system: true,
          servers: ['1.1.1.1', '8.8.8.8'],
        },
      },
    ]);
  });

  it('shows each server’s answer with its time and highlights the ones that differ', async () => {
    open(connected());

    await lookUp('intranet.lab.local');

    await waitFor(() =>
      expect(answers()).toEqual([
        ['System · 192.168.50.1', '3.2 ms', '192.168.50.20'],
        ['Cloudflare · 1.1.1.1', 'Differs', '12 ms', 'No such name (NXDOMAIN)'],
        ['Google · 8.8.8.8', 'Differs', '18 ms', 'No such name (NXDOMAIN)'],
      ]),
    );
    expect(screen.getByRole('note')).toHaveTextContent(
      'Only your local DNS knows this name, which is normal for internal names.',
    );
  });

  it.each(['AAAA', 'MX', 'TXT', 'CNAME', 'NS', 'PTR', 'SOA'] as const)(
    'asks for %s records',
    async (kind) => {
      const service = connected();
      open(service);

      await userEvent.click(screen.getByRole('radio', { name: kind }));
      await lookUp('example.com');

      expect(service.recordedRequests.at(-1)?.params).toMatchObject({ record_type: kind });
    },
  );

  it('shows every record, and a CNAME on the way, without marking agreeing servers', async () => {
    const service = connected();
    const same = (server: string): ServerAnswer => ({
      server,
      system: false,
      status: 'answer',
      records: [
        { record_type: 'CNAME', value: 'mail.example.net', ttl: 60 },
        { record_type: 'MX', value: '10 mx1.example.net', ttl: 60 },
        { record_type: 'MX', value: '20 mx2.example.net', ttl: 60 },
      ],
      time_ms: 20,
      detail: null,
    });
    const reversed = same('8.8.8.8');
    reversed.records.reverse();
    service.respond(LOOKUP, {
      query: 'example.com',
      record_type: 'MX',
      answers: [same('1.1.1.1'), reversed],
    });
    open(service);

    await userEvent.click(screen.getByRole('radio', { name: 'MX' }));
    await lookUp('example.com');

    await waitFor(() =>
      expect(answers()[0]).toEqual([
        'Cloudflare · 1.1.1.1',
        '20 ms',
        'CNAME mail.example.net',
        '10 mx1.example.net',
        '20 mx2.example.net',
      ]),
    );
    expect(answers()[1]).toEqual(answers()[0].map((l, i) => (i === 0 ? 'Google · 8.8.8.8' : l)));
    expect(screen.queryByText('Differs')).toBeNull();
  });

  it('sorts mail servers by preference, as servers send them in any order', async () => {
    const service = connected();
    service.respond(LOOKUP, {
      query: 'gmail.com',
      record_type: 'MX',
      answers: [
        {
          server: '1.1.1.1',
          system: false,
          status: 'answer',
          records: ['30 alt3.x', '5 main.x', '10 alt1.x'].map((value) => ({
            record_type: 'MX',
            value,
            ttl: 60,
          })),
          time_ms: 7,
          detail: null,
        },
      ],
    });
    open(service);

    await userEvent.click(screen.getByRole('radio', { name: 'MX' }));
    await lookUp('gmail.com');

    await waitFor(() =>
      expect(answers()[0]).toEqual([
        'Cloudflare · 1.1.1.1',
        '7 ms',
        '5 main.x',
        '10 alt1.x',
        '30 alt3.x',
      ]),
    );
  });

  it('asks only the servers that are switched on, and servers added by address', async () => {
    const service = connected();
    open(service);

    await userEvent.click(screen.getByRole('button', { name: 'System' }));
    await userEvent.click(screen.getByRole('button', { name: '8.8.8.8' }));
    await userEvent.click(screen.getByRole('button', { name: '+ Server' }));
    await userEvent.type(screen.getByRole('textbox', { name: 'DNS server address' }), '9.9.9.9');
    await userEvent.click(screen.getByRole('button', { name: 'Add' }));
    await lookUp('example.com');

    expect(service.recordedRequests.at(-1)?.params).toMatchObject({
      system: false,
      servers: ['1.1.1.1', '9.9.9.9'],
    });
  });

  it('cannot look up with no server chosen', async () => {
    open(connected());

    await userEvent.type(screen.getByRole('textbox', { name: 'Name or IP' }), 'example.com');
    for (const name of ['System', '1.1.1.1', '8.8.8.8']) {
      await userEvent.click(screen.getByRole('button', { name }));
    }

    expect(screen.getByRole('button', { name: 'Look up' })).toBeDisabled();
  });

  it('says why a lookup was refused', async () => {
    const service = connected();
    service.respond(LOOKUP, () => {
      throw new ServiceError('invalid_name');
    });
    open(service);

    await lookUp('bad..name');

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Type a host name, or an IP address for PTR.',
    );
  });

  it('flushes the DNS cache in one click', async () => {
    const service = connected();
    service.respond(FIX, { fix: 'flush_dns', adapters: [], restart_needed: false });
    open(service);

    await userEvent.click(screen.getByRole('button', { name: 'Flush DNS cache' }));

    expect(service.recordedRequests).toContainEqual({ method: FIX, params: { fix: 'flush_dns' } });
    expect(await screen.findByText('DNS cache flushed')).toBeInTheDocument();
  });

  it('copies the answers', async () => {
    const user = userEvent.setup();
    open(connected());
    await user.type(screen.getByRole('textbox', { name: 'Name or IP' }), 'intranet.lab.local');
    await user.click(screen.getByRole('button', { name: 'Look up' }));
    const list = await screen.findByRole('list', { name: 'Answers' });
    expect(within(list).getAllByRole('listitem')).toHaveLength(3);

    await user.click(screen.getByRole('button', { name: 'Copy' }));

    expect(await navigator.clipboard.readText()).toBe(
      [
        'A intranet.lab.local',
        'System · 192.168.50.1  3.2 ms',
        '  192.168.50.20',
        'Cloudflare · 1.1.1.1  12 ms',
        '  No such name (NXDOMAIN)',
        'Google · 8.8.8.8  18 ms',
        '  No such name (NXDOMAIN)',
      ].join('\n'),
    );
  });
});
