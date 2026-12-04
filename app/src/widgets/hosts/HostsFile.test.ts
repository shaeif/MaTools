import { describe, expect, it } from 'vitest';
import { screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import { SAVE, STATE, isAddress, isHostName, type HostsEntry, type HostsState } from './hosts';

const entry = (
  line: number | null,
  enabled: boolean,
  address: string,
  name: string,
  comment: string | null = null,
): HostsEntry => ({ line, enabled, address, names: [name], comment });

const file: HostsState = {
  version: 'v1',
  entries: [
    entry(20, true, '192.168.50.20', 'printer.lab', 'office printer'),
    entry(21, true, '192.168.50.150', 'nas.lab'),
    entry(22, true, '127.0.0.1', 'dev.local', 'local web dev'),
    entry(23, false, '10.0.0.5', 'old-server.lab', 'moved'),
    entry(24, true, '0.0.0.0', 'ads.example.com', 'blocked'),
  ],
};

function open() {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(STATE, file);
  const rendered = renderWidgetWindow(tools.hosts, 'large', { service });
  return { service, window: rendered.window };
}

const rows = () => within(screen.getByRole('list', { name: 'Entries' })).getAllByRole('listitem');
const saveRequests = (service: FakeServiceClient) =>
  service.recordedRequests.filter((r) => r.method === SAVE);

describe('Hosts File', () => {
  it('is a widget titled Hosts File', () => {
    open();

    expect(screen.getByRole('region', { name: 'Hosts File widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Hosts File' })).toBeInTheDocument();
  });

  it('lists the entries, enabled or not', async () => {
    open();

    await waitFor(() => expect(rows()).toHaveLength(5));
    expect(rows()[0]).toHaveTextContent('192.168.50.20 printer.lab office printer');
    expect(screen.getByRole('checkbox', { name: 'Enable printer.lab' })).toBeChecked();
    expect(screen.getByRole('checkbox', { name: 'Enable old-server.lab' })).not.toBeChecked();
  });

  it('saves switched, removed and added entries in one go, with DNS flushed', async () => {
    const user = userEvent.setup();
    const { service } = open();
    service.respond(SAVE, (params: unknown) => ({
      state: { version: 'v2', entries: (params as { entries: HostsEntry[] }).entries },
      backup: 'hosts.bak',
      dns_flushed: true,
    }));
    await waitFor(() => expect(rows()).toHaveLength(5));
    expect(screen.getByRole('button', { name: 'Save' })).toBeDisabled();

    await user.click(screen.getByRole('checkbox', { name: 'Enable old-server.lab' }));
    await user.click(screen.getByRole('button', { name: 'Remove ads.example.com' }));
    await user.type(screen.getByLabelText('IP address'), '192.168.50.3');
    await user.type(screen.getByLabelText('Hostname'), 'access-sw-02.lab');
    await user.click(screen.getByRole('button', { name: 'Add' }));
    expect(screen.getByRole('status')).toHaveTextContent('Not saved yet');
    expect(saveRequests(service)).toHaveLength(0);

    await user.click(screen.getByRole('button', { name: 'Save' }));

    expect(await screen.findByText('Backup saved: hosts.bak')).toBeInTheDocument();
    expect(saveRequests(service)[0].params).toEqual({
      version: 'v1',
      flush_dns: true,
      entries: [
        file.entries[0],
        file.entries[1],
        file.entries[2],
        { ...file.entries[3], enabled: true },
        entry(null, true, '192.168.50.3', 'access-sw-02.lab'),
      ],
    });
    expect(screen.getByRole('button', { name: 'Save' })).toBeDisabled();
  });

  it('can save without flushing DNS', async () => {
    const user = userEvent.setup();
    const { service } = open();
    service.respond(SAVE, { state: file, backup: 'hosts.bak', dns_flushed: null });
    await waitFor(() => expect(rows()).toHaveLength(5));

    await user.click(screen.getByRole('button', { name: 'Flush DNS after saving' }));
    await user.click(screen.getByRole('checkbox', { name: 'Enable nas.lab' }));
    await user.click(screen.getByRole('button', { name: 'Save' }));

    await screen.findByText('Backup saved: hosts.bak');
    expect(saveRequests(service)[0].params).toMatchObject({ flush_dns: false });
  });

  it('refuses an entry that is not an address and a name', async () => {
    const user = userEvent.setup();
    open();
    await waitFor(() => expect(rows()).toHaveLength(5));

    await user.type(screen.getByLabelText('IP address'), '192.168.50');
    await user.type(screen.getByLabelText('Hostname'), 'switch');
    await user.click(screen.getByRole('button', { name: 'Add' }));
    expect(screen.getByRole('alert')).toHaveTextContent('Enter an IPv4 or IPv6 address.');

    await user.clear(screen.getByLabelText('IP address'));
    await user.type(screen.getByLabelText('IP address'), '192.168.50.3');
    await user.clear(screen.getByLabelText('Hostname'));
    await user.type(screen.getByLabelText('Hostname'), 'two words');
    await user.click(screen.getByRole('button', { name: 'Add' }));
    expect(screen.getByRole('alert')).toHaveTextContent('Enter a host name');
    expect(rows()).toHaveLength(5);
  });

  it('says when the file changed on disk, and Revert reads it again', async () => {
    const user = userEvent.setup();
    const { service } = open();
    service.respond(SAVE, () => {
      throw new ServiceError('changed_on_disk');
    });
    await waitFor(() => expect(rows()).toHaveLength(5));
    await user.click(screen.getByRole('button', { name: 'Remove nas.lab' }));

    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(
      await screen.findByText('The file changed on disk. Revert to read it again.'),
    ).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Revert' }));
    await waitFor(() => expect(rows()).toHaveLength(5));
  });

  it('warns when DNS could not be flushed', async () => {
    const user = userEvent.setup();
    const { service } = open();
    service.respond(SAVE, { state: file, backup: 'hosts.bak', dns_flushed: false });
    await waitFor(() => expect(rows()).toHaveLength(5));

    await user.click(screen.getByRole('checkbox', { name: 'Enable nas.lab' }));
    await user.click(screen.getByRole('button', { name: 'Save' }));

    expect(
      await screen.findByText('Saved (backup: hosts.bak); DNS could not be flushed'),
    ).toBeInTheDocument();
  });

  it('searches the entries', async () => {
    const user = userEvent.setup();
    open();
    await waitFor(() => expect(rows()).toHaveLength(5));

    await user.type(screen.getByRole('searchbox', { name: 'Search entries' }), '.lab');

    expect(rows()).toHaveLength(3);
  });

  it('opens the file in Notepad', async () => {
    const { window } = open();

    await userEvent.click(screen.getByRole('button', { name: 'Open in Notepad' }));

    expect(window.hostsFileOpens).toBe(1);
  });
});

describe('hosts entry checks', () => {
  it('accepts addresses', () => {
    expect(isAddress('192.168.50.3')).toBe(true);
    expect(isAddress('::1')).toBe(true);
    expect(isAddress('fe80::1')).toBe(true);
    expect(isAddress('192.168.50')).toBe(false);
    expect(isAddress('256.1.1.1')).toBe(false);
  });

  it('accepts host names', () => {
    expect(isHostName('access-sw-02.lab')).toBe(true);
    expect(isHostName('two words')).toBe(false);
    expect(isHostName('a..b')).toBe(false);
  });
});
