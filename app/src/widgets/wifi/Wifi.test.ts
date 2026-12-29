import { afterEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { FakeWidgetWindow } from '../../lib/window/fake-window';
import { renderWidgetWindow } from '../../test/render-widget';
import { tools } from '../registry';
import {
  CHANGED,
  DISCONNECT,
  PASSWORD,
  SCAN,
  STATE,
  crowdedChannel,
  type Network,
  type WifiState,
} from './wifi';

function net(
  ssid: string,
  signal: number,
  frequency_mhz: number,
  channel: number,
  security: Network['security'],
  connected = false,
): Network {
  return { ssid, signal, frequency_mhz, channel, security, connected };
}

const lab: WifiState = {
  adapter: 'Intel(R) Wi-Fi 6 AX201 160MHz',
  connection: {
    ssid: 'Lab-5G',
    signal: 78,
    frequency_mhz: 5180,
    channel: 36,
    width_mhz: 80,
    link_mbps: 866,
    security: 'wpa3_personal',
    generation: 6,
  },
  networks: [
    net('Lab-5G', 78, 5180, 36, 'wpa3_personal', true),
    net('Lab-2G', 60, 2437, 6, 'wpa2_personal'),
    net('Guest', 55, 2437, 6, 'open'),
    net('DIRECT-printer', 40, 2437, 6, 'wpa2_personal'),
    net('Neighbour-5G', 35, 5745, 149, 'wpa2_personal'),
    net('', 10, 2462, 11, 'wpa2_personal'),
  ],
};

function open(state: WifiState = lab) {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(STATE, state);
  renderWidgetWindow(tools.wifi, 'large', { service });
  return service;
}

const rows = () =>
  within(screen.getByRole('list', { name: 'Nearby networks' })).getAllByRole('listitem');

describe('Wi-Fi', () => {
  it('is a widget titled Wi-Fi', () => {
    open();

    expect(screen.getByRole('region', { name: 'Wi-Fi widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Wi-Fi' })).toBeInTheDocument();
  });

  it('shows the current connection’s quality', async () => {
    open();

    expect(await screen.findByText('Signal 78% · 5 GHz · channel 36 (80 MHz)')).toBeInTheDocument();
    expect(screen.getByText('Link 866 Mbps · WPA3-Personal · Wi-Fi 6')).toBeInTheDocument();
  });

  it('lists the networks around with signal, band, channel and security', async () => {
    open();

    await waitFor(() => expect(rows()).toHaveLength(6));
    const first = rows()[0];
    expect(first).toHaveTextContent('Lab-5G');
    expect(first).toHaveTextContent('Connected');
    expect(first).toHaveTextContent('5 GHz · ch 36');
    expect(first).toHaveTextContent('WPA3');
    expect(within(first).getByRole('img', { name: 'Signal 4 of 4' })).toBeInTheDocument();
    expect(rows()[2]).toHaveTextContent('Guest 2.4 GHz · ch 6 Open');
    expect(rows()[5]).toHaveTextContent('Hidden network');
  });

  it('hints at a clearer channel when 2.4 GHz channel 6 is crowded', async () => {
    open();

    expect(await screen.findByRole('note')).toHaveTextContent(
      '2.4 GHz channel 6 is crowded (3 networks). Channel 1 or 11 is clearer.',
    );
  });

  it('gives no hint while the channels are quiet', async () => {
    open({ ...lab, networks: lab.networks.slice(0, 3) });

    await waitFor(() => expect(rows()).toHaveLength(3));
    expect(screen.queryByRole('note')).not.toBeInTheDocument();
  });

  it('shows the saved password inside the card, and copies it', async () => {
    const user = userEvent.setup();
    const service = open();
    service.respond(PASSWORD, { ssid: 'Lab-5G', password: 'tea & biscuits' });

    await user.click(await screen.findByRole('button', { name: 'Show saved password' }));

    expect(await screen.findByText('tea & biscuits')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Copy' }));
    expect(await navigator.clipboard.readText()).toBe('tea & biscuits');

    await user.click(screen.getByRole('button', { name: 'Hide password' }));
    expect(screen.queryByText('tea & biscuits')).not.toBeInTheDocument();
  });

  it('says when Windows won’t reveal the password', async () => {
    const service = open();
    service.respond(PASSWORD, () => {
      throw new ServiceError('password_hidden');
    });

    await userEvent.click(await screen.findByRole('button', { name: 'Show saved password' }));

    expect(await screen.findByText('Windows would not reveal the password.')).toBeInTheDocument();
  });

  it('asks before disconnecting, inside the card', async () => {
    const user = userEvent.setup();
    const service = open();
    service.respond(DISCONNECT, { ...lab, connection: null, networks: [] });

    await user.click(await screen.findByRole('button', { name: 'Disconnect' }));
    const ask = screen.getByRole('alertdialog', { name: 'Disconnect from Lab-5G?' });
    expect(service.recordedRequests.some((r) => r.method === DISCONNECT)).toBe(false);

    await user.click(within(ask).getByRole('button', { name: 'Disconnect' }));

    expect(await screen.findByText('Not connected')).toBeInTheDocument();
    expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
  });

  it('cancelling keeps the connection', async () => {
    const user = userEvent.setup();
    const service = open();

    await user.click(await screen.findByRole('button', { name: 'Disconnect' }));
    await user.click(screen.getByRole('button', { name: 'Cancel' }));

    expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
    expect(service.recordedRequests.some((r) => r.method === DISCONNECT)).toBe(false);
  });

  it('rescans on request', async () => {
    const service = open();
    service.respond(SCAN, { ...lab, networks: lab.networks.slice(0, 2) });

    await userEvent.click(await screen.findByRole('button', { name: 'Rescan' }));

    await waitFor(() => expect(rows()).toHaveLength(2));
  });

  it('follows changes from the service', async () => {
    const service = open();
    await screen.findByText('Signal 78% · 5 GHz · channel 36 (80 MHz)');

    service.emit(CHANGED, { ...lab, connection: { ...lab.connection!, signal: 41 } });

    expect(await screen.findByText('Signal 41% · 5 GHz · channel 36 (80 MHz)')).toBeInTheDocument();
  });

  it('says when the PC has no Wi-Fi', async () => {
    open({ adapter: null, connection: null, networks: [] });

    expect(await screen.findByText('This PC has no Wi-Fi adapter.')).toBeInTheDocument();
  });
});

describe('crowded channels', () => {
  const on = (channel: number) => net(`n${channel}`, 50, 2407 + channel * 5, channel, 'open');

  it('names the busiest channel with three or more networks', () => {
    expect(crowdedChannel([on(1), on(1), on(1), on(6)])).toEqual({
      channel: 1,
      count: 3,
      clearer: [6, 11],
    });
  });

  it('suggests only channels overlapped by fewer networks than the crowded one has', () => {
    // 6 has 3; 1 is overlapped only by channel 3; 11 is as busy as 6.
    const networks = [on(6), on(6), on(6), on(3), on(11), on(11), on(11), on(9)];
    expect(crowdedChannel(networks)).toEqual({ channel: 6, count: 3, clearer: [1] });
  });

  it('ignores 5 GHz networks', () => {
    const fast = net('fast', 50, 5180, 36, 'open');
    expect(crowdedChannel([fast, fast, fast])).toBeNull();
  });
});

describe('Wi-Fi: the location permission', () => {
  afterEach(() => vi.useRealTimers());

  it('says what Windows is asking while it waits for the answer', async () => {
    const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
    let answer: (state: WifiState) => void = () => {};
    service.respond(STATE, () => new Promise<WifiState>((resolve) => (answer = resolve)));
    renderWidgetWindow(tools.wifi, 'large', { service });

    expect(
      await screen.findByText(
        /Windows may be asking to share your location/,
        {},
        { timeout: 3000 },
      ),
    ).toBeInTheDocument();

    answer(lab);
    expect(await screen.findByText('Nearby networks')).toBeInTheDocument();
    expect(screen.queryByText(/Windows may be asking/)).not.toBeInTheDocument();
  });

  it.each(['large', 'small'] as const)(
    'explains a refusal, opens the setting and carries on once allowed (%s)',
    async (size) => {
      vi.useFakeTimers({ shouldAdvanceTime: true });
      const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
      const window = new FakeWidgetWindow();
      service.respond(STATE, () => {
        throw new ServiceError('location_denied');
      });
      renderWidgetWindow(tools.wifi, size, { service, window });

      expect(await screen.findByText(/Allow MaTools to use your location/)).toBeInTheDocument();
      await fireEvent.click(screen.getByRole('button', { name: 'Open location settings' }));
      expect(window.locationSettingsOpens).toBe(1);

      service.respond(STATE, lab);
      await vi.advanceTimersByTimeAsync(5000);
      expect(await screen.findAllByText('Lab-5G')).not.toHaveLength(0);
      expect(screen.queryByText(/Allow MaTools/)).not.toBeInTheDocument();
    },
  );
});
