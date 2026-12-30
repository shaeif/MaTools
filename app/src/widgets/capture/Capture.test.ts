// Seam 2: the Packet Capture widget against a fake service that holds a
// list of packets.
import { screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { FakeWidgetWindow } from '../../lib/window/fake-window';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import type { CaptureState, Packet, PacketsRequest, Statistics } from './capture';

const idle: CaptureState = {
  npcap: true,
  running: false,
  settings: {
    interface_id: null,
    filter: '',
    promiscuous: true,
    snapshot: null,
    stop_packets: null,
    stop_seconds: null,
    stop_megabytes: 100,
    save: true,
    folder: 'C:\\Logs\\Captures',
  },
  run: 0,
  started_ms: null,
  ended_ms: null,
  ended: null,
  packets: 0,
  bytes: 0,
  dropped: 0,
  file: null,
  opened: null,
  kept: 0,
  partial: false,
};

function packet(id: number, change: Partial<Packet> = {}): Packet {
  return {
    id,
    time_us: 1_767_225_600_000_000 + id * 1_500_000,
    source: '192.168.50.23',
    destination: '192.168.50.1',
    protocol: 'DNS',
    length: 80,
    info: `query A host${id}.lan`,
    stream: { tcp: false, number: 0 },
    note: null,
    ...change,
  };
}

const running = (count: number): CaptureState => ({
  ...idle,
  running: true,
  run: 1,
  started_ms: 1_767_225_600_000,
  packets: count,
  kept: count,
  bytes: count * 80,
  file: { folder: 'C:\\Logs\\Captures', name: 'capture-1.pcap', size: 2048 },
});

function scene(held: Packet[] = [], state = held.length ? running(held.length) : idle) {
  const service = new FakeServiceClient({
    state: 'connected',
    version: '1.0.0',
  });
  const window = new FakeWidgetWindow();
  service.respond('capture.state', state);
  service.respond('capture.interfaces', {
    interfaces: [
      {
        id: '{eth}',
        name: 'Ethernet',
        description: 'Intel I219-V',
        address: '192.168.50.23',
        connected: true,
        loopback: false,
      },
      {
        id: 'Loopback',
        name: null,
        description: 'Adapter for loopback traffic capture',
        address: null,
        connected: true,
        loopback: true,
      },
      {
        id: '{wifi}',
        name: 'Wi-Fi',
        description: 'Intel AX211',
        address: null,
        connected: false,
        loopback: false,
      },
    ],
  });
  // `dns` and `tcp` by protocol; `bad` can't be read.
  service.respond('capture.packets', ({ after, before, filter }: PacketsRequest) => {
    if (filter === 'bad') throw new ServiceError('bad_display_filter', '“bad” is unknown');
    const found = held.filter(
      (p) =>
        p.id > after &&
        (before === undefined || p.id < before) &&
        (filter === '' || p.protocol.toLowerCase() === filter),
    );
    return { run: 1, packets: found.slice(-500), matching: found.length };
  });
  return { service, window, held };
}

const rows = () => screen.queryAllByRole('option').filter((row) => row.closest('.lines'));
const sent = (service: FakeServiceClient, method: string) =>
  service.recordedRequests.filter((r) => r.method === method).map((r) => r.params);

describe('Packet Capture', () => {
  it('captures on the chosen interface with the chosen configuration', async () => {
    const { service, window } = scene();
    service.respond('capture.start', running(0));
    renderWidgetWindow(tools.capture, 'large', { service, window });
    const user = userEvent.setup();
    const choice = await screen.findByRole('combobox', {
      name: 'Interface to capture on',
    });
    await within(choice).findByRole('option', {
      name: 'Wi-Fi (not connected)',
    });
    expect(choice).toHaveValue('{eth}');

    await user.selectOptions(choice, 'This PC only (loopback)');
    await user.type(screen.getByRole('textbox', { name: 'Capture filter' }), 'port 53');
    await user.click(screen.getByRole('button', { name: 'Options' }));
    await user.selectOptions(
      screen.getByRole('combobox', { name: 'Keep of each packet' }),
      'First 128 bytes',
    );
    await user.type(screen.getByRole('spinbutton', { name: 'Stop after packets' }), '1000');
    await user.clear(screen.getByRole('spinbutton', { name: 'Stop at MB' }));
    await user.click(screen.getByRole('checkbox', { name: /promiscuous/ }));
    await user.click(screen.getByRole('button', { name: 'Start' }));

    expect(sent(service, 'capture.start')).toEqual([
      {
        ...idle.settings,
        interface_id: 'Loopback',
        filter: 'port 53',
        snapshot: 128,
        stop_packets: 1000,
        stop_megabytes: null,
        promiscuous: false,
      },
    ]);
    expect(await screen.findByRole('button', { name: 'Stop' })).toBeEnabled();
    expect(choice).toBeDisabled();
  });

  it('fills in a common capture filter', async () => {
    const { service, window } = scene();
    renderWidgetWindow(tools.capture, 'large', { service, window });
    await userEvent.selectOptions(
      await screen.findByRole('combobox', { name: 'Common capture filters' }),
      'DHCP',
    );
    expect(screen.getByRole('textbox', { name: 'Capture filter' })).toHaveValue(
      'port 67 or port 68',
    );
  });

  it('says what is wrong with a capture filter', async () => {
    const { service, window } = scene();
    service.respond('capture.start', () => {
      throw new ServiceError('bad_filter', 'syntax error');
    });
    renderWidgetWindow(tools.capture, 'large', { service, window });
    const start = await screen.findByRole('button', { name: 'Start' });
    await waitFor(() => expect(start).toBeEnabled());
    await userEvent.click(start);
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'The capture filter can’t be used: syntax error',
    );
  });

  it('shows packets as they come and where they are saved', async () => {
    const { service, window, held } = scene([packet(1)]);
    renderWidgetWindow(tools.capture, 'large', { service, window });
    await waitFor(() => expect(rows()).toHaveLength(1));

    held.push(packet(2, { protocol: 'TCP', note: 'retransmission', info: '80 → 5000' }));
    service.emit('capture.changed', { ...running(2), dropped: 3 });

    await waitFor(() => expect(rows()).toHaveLength(2));
    expect(rows()[0]).toHaveTextContent('query A host1.lan');
    expect(rows()[1]).toHaveTextContent('1.500000');
    expect(rows()[1]).toHaveTextContent('[Retransmission] 80 → 5000');
    expect(sent(service, 'capture.packets').at(-1)).toMatchObject({ after: 1 });
    expect(screen.getByText(/2 packets, 160 B · 3 missed/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'capture-1.pcap (2.0 KB)' }));
    expect(window.recordedOpenedFolders).toEqual(['C:\\Logs\\Captures']);
  });

  it('starts the list over for a new capture', async () => {
    const { service, window, held } = scene([packet(1), packet(2)]);
    renderWidgetWindow(tools.capture, 'large', { service, window });
    await waitFor(() => expect(rows()).toHaveLength(2));

    held.splice(0, 2, packet(1, { info: 'another' }));
    service.emit('capture.changed', { ...running(1), run: 2 });

    await waitFor(() => expect(rows()).toHaveLength(1));
    expect(rows()[0]).toHaveTextContent('another');
  });

  it('shows only what the display filter lets through, or what is wrong with it', async () => {
    const { service, window } = scene([packet(1), packet(2, { protocol: 'TCP' })]);
    renderWidgetWindow(tools.capture, 'large', { service, window });
    await waitFor(() => expect(rows()).toHaveLength(2));
    const filter = screen.getByRole('searchbox', { name: 'Display filter' });

    await userEvent.type(filter, 'tcp');
    await waitFor(() => expect(rows()).toHaveLength(1));
    expect(screen.getByText('1 of 2 packets')).toBeInTheDocument();

    await userEvent.clear(filter);
    await userEvent.type(filter, 'bad');
    expect(await screen.findByText('Display filter: “bad” is unknown.')).toBeVisible();
    expect(filter).toHaveAttribute('aria-invalid', 'true');
  });

  it('goes back to older packets', async () => {
    const { service, window } = scene(Array.from({ length: 700 }, (_, i) => packet(i + 1)));
    renderWidgetWindow(tools.capture, 'large', { service, window });
    await waitFor(() => expect(rows()).toHaveLength(500));
    expect(rows()[0]).toHaveTextContent('host201.lan');

    await userEvent.click(screen.getByRole('button', { name: 'Show older packets' }));

    await waitFor(() => expect(rows()).toHaveLength(700));
    expect(screen.queryByRole('button', { name: 'Show older packets' })).toBeNull();
  });

  it('looks into a packet, and at its conversation', async () => {
    const { service, window } = scene([packet(1), packet(2)]);
    service.respond('capture.packet', ({ id }: { id: number }) => ({
      id,
      layers: [
        {
          name: 'IPv4',
          summary: 'a → b',
          start: 0,
          length: 2,
          fields: [['Time to live', '64']],
        },
        { name: 'DNS', summary: 'query', start: 2, length: 2, fields: [] },
      ],
      data: '45004142',
    }));
    service.respond('capture.follow', {
      a: '192.168.50.23:5000',
      b: '192.168.50.1:53',
      parts: [
        { from_a: true, data: '68656c6c6f' },
        { from_a: false, data: '776f726c64' },
      ],
      more: false,
    });
    renderWidgetWindow(tools.capture, 'large', { service, window });
    await waitFor(() => expect(rows()).toHaveLength(2));

    await userEvent.click(rows()[0]);
    const layers = await screen.findByRole('group', { name: 'Layers' });
    expect(within(layers).getByText('Time to live')).toBeInTheDocument();
    await userEvent.click(within(layers).getByText('DNS'));
    const marked = screen.getByRole('group', { name: 'Bytes' }).querySelectorAll('mark');
    expect([...marked].map((m) => m.textContent)).toEqual(['41 42 ', 'AB']);

    screen.getByRole('listbox', { name: 'Packets' }).focus();
    await userEvent.keyboard('{ArrowDown}');
    expect(rows()[1]).toHaveAttribute('aria-selected', 'true');

    await userEvent.click(screen.getByRole('button', { name: 'Follow conversation' }));
    expect(await screen.findByText('hello')).toBeInTheDocument();
    await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Which side to show' }), [
      '192.168.50.1:53 sent 5 B',
    ]);
    expect(screen.queryByText('hello')).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Show its packets' }));
    expect(screen.getByRole('searchbox', { name: 'Display filter' })).toHaveValue(
      'udp.stream == 0',
    );
  });

  it('sums the packets up and leads back to them', async () => {
    const { service, window } = scene([packet(1)], {
      ...running(1),
      running: false,
    });
    service.respond('capture.statistics', {
      packets: 1,
      bytes: 80,
      duration_us: 0,
      protocols: [
        { name: 'Ethernet', depth: 0, packets: 1, bytes: 80 },
        { name: 'IPv4', depth: 1, packets: 1, bytes: 80 },
      ],
      conversations: [],
      endpoints: [
        {
          address: '192.168.50.23',
          packets_sent: 1,
          bytes_sent: 80,
          packets_received: 0,
          bytes_received: 0,
        },
      ],
      step_seconds: 1,
      over_time: [{ at: 0, packets: 1, bytes: 80 }],
      notes: [{ note: 'reset', packets: 2 }],
    } satisfies Statistics);
    renderWidgetWindow(tools.capture, 'large', { service, window });

    await userEvent.click(await screen.findByRole('tab', { name: 'Statistics' }));
    expect(await screen.findByRole('button', { name: 'Reset: 2' })).toBeInTheDocument();
    expect(screen.getAllByText('100.0%')).toHaveLength(2);
    await userEvent.click(screen.getByRole('button', { name: 'Show' }));

    expect(screen.getByRole('tab', { name: 'Packets' })).toHaveAttribute('aria-selected', 'true');
    expect(screen.getByRole('searchbox', { name: 'Display filter' })).toHaveValue(
      'ip.addr == 192.168.50.23',
    );
  });

  it('opens a capture file, and says when it is none', async () => {
    const { service, window } = scene();
    service.respond('capture.open', {
      ...idle,
      run: 1,
      packets: 5,
      kept: 5,
      opened: 'C:\\a.pcap',
    });
    renderWidgetWindow(tools.capture, 'large', { service, window });
    const open = await screen.findByRole('button', { name: 'Open file…' });
    await waitFor(() => expect(open).toBeEnabled());

    await userEvent.click(open);
    expect(sent(service, 'capture.open')).toEqual([]);

    window.setPickedFile('C:\\a.pcap');
    await userEvent.click(open);
    expect(sent(service, 'capture.open')).toEqual([{ path: 'C:\\a.pcap' }]);
    expect(await screen.findByText('C:\\a.pcap: 5 packets')).toBeInTheDocument();

    service.respond('capture.open', () => {
      throw new ServiceError('not_a_capture');
    });
    await userEvent.click(open);
    expect(await screen.findByRole('alert')).toHaveTextContent('not a .pcap or .pcapng');
  });

  it('saves and exports what is shown, every page of it', async () => {
    const many = Array.from({ length: 700 }, (_, i) => packet(i + 1));
    const { service, window } = scene(many, {
      ...running(700),
      running: false,
    });
    window.setPickedFolder('D:\\Work');
    window.setSavePath('D:\\Work\\packets.csv');
    service.respond('capture.save', {
      file: { folder: 'D:\\Work', name: 'capture-2.pcap', size: 1 },
      packets: 700,
    });
    renderWidgetWindow(tools.capture, 'large', { service, window });
    await waitFor(() => expect(rows()).toHaveLength(500));
    await userEvent.type(screen.getByRole('searchbox', { name: 'Display filter' }), 'dns');

    await userEvent.click(screen.getByRole('button', { name: 'Save shown as .pcap…' }));
    expect(await screen.findByText('Saved 700 packets as capture-2.pcap')).toBeInTheDocument();
    expect(sent(service, 'capture.save')).toEqual([{ filter: 'dns', folder: 'D:\\Work' }]);

    await waitFor(() => expect(rows()).toHaveLength(500));
    await userEvent.click(screen.getByRole('button', { name: 'Export CSV…' }));
    await waitFor(() => expect(window.recordedSaves).toHaveLength(1));
    const lines = window.recordedSaves[0].contents.trim().split('\r\n');
    expect(lines).toHaveLength(701);
    expect(lines[1]).toContain('host1.lan');
    expect(lines[700]).toContain('host700.lan');
  });

  it('can be stopped while a file is being chosen', async () => {
    const { service, window } = scene([packet(1)]);
    service.respond('capture.stop', { ...running(1), running: false, ended: 'stopped' });
    let choose: (folder: string | null) => void = () => {};
    window.pickFolder = () => new Promise((resolve) => (choose = resolve));
    renderWidgetWindow(tools.capture, 'large', { service, window });
    await waitFor(() => expect(rows()).toHaveLength(1));
    const save = screen.getByRole('button', { name: 'Save as .pcap…' });

    await userEvent.click(save);
    expect(save).toBeDisabled();
    await userEvent.click(screen.getByRole('button', { name: 'Stop' }));

    expect(await screen.findByRole('button', { name: 'Start' })).toBeEnabled();
    choose(null);
    await waitFor(() => expect(save).toBeEnabled());
    expect(sent(service, 'capture.save')).toEqual([]);
  });

  it('asks for Npcap when it is missing, but still opens files', async () => {
    const { service, window } = scene([], { ...idle, npcap: false });
    service.respond('capture.interfaces', () => {
      throw new ServiceError('npcap_missing');
    });
    renderWidgetWindow(tools.capture, 'large', { service, window });

    expect(await screen.findByText('Npcap is not installed.')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Start' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Open file…' })).toBeEnabled();
  });

  it('asks for no packets while the account is not approved', async () => {
    const { service, window } = scene([packet(1)]);
    service.setPermission('not_approved');
    renderWidgetWindow(tools.capture, 'large', { service, window });

    await screen.findByText(/1 packet, 80 B/);
    expect(sent(service, 'capture.packets')).toEqual([]);
    expect(screen.getByRole('button', { name: 'Stop' })).toBeDisabled();
  });
});
