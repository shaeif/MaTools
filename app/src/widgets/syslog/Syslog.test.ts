import { describe, expect, it } from 'vitest';
import { screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { FakeWidgetWindow } from '../../lib/window/fake-window';
import { renderWidgetWindow } from '../../test/render-widget';
import { ADAPTERS, type Adapter } from '../ip-config/adapters';
import { tools } from '../registry';
import {
  MESSAGE,
  MESSAGES,
  START,
  STATE,
  SET_SAVING,
  STOP,
  type SaveSettings,
  type SyslogMessage,
  type SyslogState,
} from './syslog';

const wifi: Adapter = {
  id: '{W}',
  name: 'Wi-Fi',
  description: 'Intel(R) Wi-Fi 6 AX201',
  connected: true,
  speed_bps: 866_000_000,
  mac: null,
  dhcp: true,
  addresses: [{ address: '192.168.1.12', prefix: 24 }],
  gateway: '192.168.1.1',
  dns: [],
  dns_automatic: true,
};

const lab: Adapter = {
  ...wifi,
  id: '{L}',
  name: 'Lab',
  description: 'USB 2.5GbE',
  dhcp: false,
  addresses: [{ address: '10.0.50.1', prefix: 24 }],
  gateway: null,
};

const saveOff: SaveSettings = {
  enabled: false,
  folder: 'C:\\Logs\\Syslog',
  new_file: 'every_day',
  keep_days: 30,
};

const stopped: SyslogState = {
  running: false,
  adapter_id: null,
  address: null,
  saving: saveOff,
  writing: null,
  save_failed: false,
};

/** 16:42:07 on 3 Dec 2026 in this PC's time zone. */
const at = (minute: number, second: number) => new Date(2026, 11, 3, 16, minute, second).getTime();

function message(id: number, partial: Partial<SyslogMessage>): SyslogMessage {
  return {
    id,
    received_at: at(42, 7),
    from: '192.168.1.50',
    device: 'core-sw-01',
    severity: 'info',
    facility: 23,
    text: 'hello',
    ...partial,
  };
}

function serviceWith(state: SyslogState, messages: SyslogMessage[] = []) {
  const service = new FakeServiceClient({ state: 'connected', version: '1.0.0' });
  service.respond(ADAPTERS, { adapters: [wifi, lab] });
  service.respond(STATE, state);
  service.respond(MESSAGES, { messages });
  return service;
}

function open(service: FakeServiceClient, window?: FakeWidgetWindow) {
  return renderWidgetWindow(tools.syslog, 'large', { service, window });
}

const rows = () =>
  [...screen.getByRole('log', { name: 'Messages' }).querySelectorAll('.message')].map((row) =>
    row.textContent?.replace(/\s+/g, ' ').trim(),
  );

const receiverSwitch = () => screen.getByRole('button', { name: 'Syslog receiver' });

describe('Syslog', () => {
  it('is a widget titled Syslog', () => {
    open(serviceWith(stopped));

    expect(screen.getByRole('region', { name: 'Syslog widget' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Syslog' })).toBeInTheDocument();
  });

  it('shows what the service already received, newest first, with time, device and severity', async () => {
    open(
      serviceWith({ ...stopped, running: true, adapter_id: '{W}', address: '192.168.1.12' }, [
        message(1, {
          received_at: at(41, 55),
          device: 'fw-edge',
          severity: 'warning',
          text: 'Blocked TCP 203.0.113.44:51234',
        }),
        message(2, { severity: 'error', text: '%LINK-3-UPDOWN: Gi1/0/12 changed state to down' }),
      ]),
    );

    await waitFor(() => expect(rows()).toHaveLength(2));
    expect(rows()).toEqual([
      '16:42:07 core-sw-01 Error %LINK-3-UPDOWN: Gi1/0/12 changed state to down',
      '16:41:55 fw-edge Warning Blocked TCP 203.0.113.44:51234',
    ]);
    expect(screen.getByText('2 messages · 2 devices')).toBeInTheDocument();
  });

  it('shows new messages live', async () => {
    const service = serviceWith(
      { ...stopped, running: true, adapter_id: '{W}', address: '192.168.1.12' },
      [message(1, { text: 'first' })],
    );
    open(service);
    await waitFor(() => expect(rows()).toHaveLength(1));

    service.emit(
      MESSAGE,
      message(2, { device: '192.168.1.60', severity: 'notice', text: 'second' }),
    );

    await waitFor(() => expect(rows()).toHaveLength(2));
    expect(rows()[0]).toBe('16:42:07 192.168.1.60 Notice second');
    expect(screen.getByText('2 messages · 2 devices')).toBeInTheDocument();
  });

  it('turns the receiver on, on the adapter that reaches a network', async () => {
    const service = serviceWith(stopped);
    service.respond(START, (params: { adapter_id: string }) => ({
      running: true,
      adapter_id: params.adapter_id,
      address: '192.168.1.12',
    }));
    open(service);
    expect(
      await screen.findByText('Stopped: devices’ messages are not received'),
    ).toBeInTheDocument();
    await waitFor(() => expect(receiverSwitch()).toBeEnabled());

    await userEvent.click(receiverSwitch());

    expect(service.recordedRequests).toContainEqual({
      method: START,
      params: { adapter_id: '{W}' },
    });
    expect(await screen.findByText('Listening on 192.168.1.12:514')).toBeInTheDocument();
    expect(receiverSwitch()).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByText('Waiting for messages…')).toBeInTheDocument();
  });

  it('turns the receiver off', async () => {
    const service = serviceWith({
      ...stopped,
      running: true,
      adapter_id: '{W}',
      address: '192.168.1.12',
    });
    service.respond(STOP, { ...stopped, adapter_id: '{W}' });
    open(service);
    await waitFor(() => expect(receiverSwitch()).toHaveAttribute('aria-pressed', 'true'));

    await userEvent.click(receiverSwitch());

    expect(service.recordedRequests).toContainEqual({ method: STOP });
    await waitFor(() => expect(receiverSwitch()).toHaveAttribute('aria-pressed', 'false'));
  });

  it('starts on the adapter it listened on last time', async () => {
    const service = serviceWith({ ...stopped, adapter_id: '{L}' });
    service.respond(START, { ...stopped, running: true, adapter_id: '{L}', address: '10.0.50.1' });
    open(service);
    const picker = (await screen.findByRole('combobox', {
      name: 'Listen on',
    })) as HTMLSelectElement;
    await waitFor(() => expect(picker.value).toBe('{L}'));

    await userEvent.click(receiverSwitch());

    expect(service.recordedRequests).toContainEqual({
      method: START,
      params: { adapter_id: '{L}' },
    });
  });

  it('moves a running receiver to the adapter picked', async () => {
    const service = serviceWith({
      ...stopped,
      running: true,
      adapter_id: '{W}',
      address: '192.168.1.12',
    });
    service.respond(START, { ...stopped, running: true, adapter_id: '{L}', address: '10.0.50.1' });
    open(service);
    const picker = await screen.findByRole('combobox', { name: 'Listen on' });
    await within(picker).findByRole('option', { name: 'Lab – 10.0.50.1' });

    await userEvent.selectOptions(picker, '{L}');

    expect(service.recordedRequests).toContainEqual({
      method: START,
      params: { adapter_id: '{L}' },
    });
    expect(await screen.findByText('Listening on 10.0.50.1:514')).toBeInTheDocument();
  });

  it('explains why the receiver could not start', async () => {
    const service = serviceWith(stopped);
    service.respond(START, () => {
      throw new ServiceError('port_in_use');
    });
    open(service);
    await waitFor(() => expect(receiverSwitch()).toBeEnabled());

    await userEvent.click(receiverSwitch());

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Another program is using UDP 514. Close it and try again.',
    );
    expect(receiverSwitch()).toHaveAttribute('aria-pressed', 'false');
  });

  it('follows the receiver when it is stopped elsewhere', async () => {
    const service = serviceWith({
      ...stopped,
      running: true,
      adapter_id: '{W}',
      address: '192.168.1.12',
    });
    open(service);
    await waitFor(() => expect(receiverSwitch()).toHaveAttribute('aria-pressed', 'true'));

    service.respond(STATE, { ...stopped, adapter_id: '{W}' });
    service.setServerRunning('syslog', false);

    await waitFor(() => expect(receiverSwitch()).toHaveAttribute('aria-pressed', 'false'));
  });
});

const listening: SyslogState = {
  ...stopped,
  running: true,
  adapter_id: '{W}',
  address: '192.168.1.12',
};

const mixed = [
  message(1, { device: 'core-sw-01', severity: 'error', text: '%LINK-3-UPDOWN: Gi1/0/12 down' }),
  message(2, { device: 'fw-edge', severity: 'warning', text: 'Blocked TCP 203.0.113.44' }),
  message(3, { device: 'core-sw-01', severity: 'info', text: '%SYS-6-LOGGINGHOST_STARTSTOP' }),
  message(4, { device: 'fw-edge', severity: 'debug', text: 'packet trace' }),
];

const texts = () => rows().map((row) => row?.split(' ').slice(3).join(' '));
const chip = (name: string) =>
  within(screen.getByRole('group', { name: 'Severities shown' })).getByRole('button', { name });

describe('Syslog filters, search, pause and clear', () => {
  it('hides debug messages at first', async () => {
    open(serviceWith(listening, mixed));

    await waitFor(() => expect(rows()).toHaveLength(3));
    expect(texts()).toEqual([
      '%SYS-6-LOGGINGHOST_STARTSTOP',
      'Blocked TCP 203.0.113.44',
      '%LINK-3-UPDOWN: Gi1/0/12 down',
    ]);
    expect(chip('Debug')).toHaveAttribute('aria-pressed', 'false');
  });

  it('shows and hides severities with the chips', async () => {
    open(serviceWith(listening, mixed));
    await waitFor(() => expect(rows()).toHaveLength(3));

    await userEvent.click(chip('Errors'));
    await userEvent.click(chip('Debug'));

    expect(texts()).toEqual([
      'packet trace',
      '%SYS-6-LOGGINGHOST_STARTSTOP',
      'Blocked TCP 203.0.113.44',
    ]);
  });

  it('shows one device', async () => {
    open(serviceWith(listening, mixed));
    const devices = screen.getByRole('combobox', { name: 'Device' });
    await within(devices).findByRole('option', { name: 'fw-edge' });

    await userEvent.selectOptions(devices, 'fw-edge');

    expect(texts()).toEqual(['Blocked TCP 203.0.113.44']);
  });

  it('searches the text', async () => {
    open(serviceWith(listening, mixed));
    await waitFor(() => expect(rows()).toHaveLength(3));

    await userEvent.type(screen.getByRole('searchbox', { name: 'Search messages' }), 'updown');

    expect(texts()).toEqual(['%LINK-3-UPDOWN: Gi1/0/12 down']);
    expect(screen.getByText('1 message · 1 device')).toBeInTheDocument();
  });

  it('filters live messages too', async () => {
    const service = serviceWith(listening, mixed);
    open(service);
    await waitFor(() => expect(rows()).toHaveLength(3));
    await userEvent.click(chip('Warnings'));

    service.emit(MESSAGE, message(5, { severity: 'warning', text: 'hidden' }));
    service.emit(MESSAGE, message(6, { severity: 'critical', text: 'shown' }));

    await waitFor(() => expect(texts()[0]).toBe('shown'));
    expect(texts()).not.toContain('hidden');
  });

  it('pauses the view while messages keep arriving', async () => {
    const service = serviceWith(listening, mixed);
    open(service);
    await waitFor(() => expect(rows()).toHaveLength(3));

    await userEvent.click(screen.getByRole('button', { name: 'Pause' }));
    service.emit(MESSAGE, message(5, { severity: 'error', text: 'while paused' }));

    expect(await screen.findByText('Paused · 1 new')).toBeInTheDocument();
    expect(texts()).not.toContain('while paused');

    await userEvent.click(screen.getByRole('button', { name: 'Resume' }));

    expect(texts()[0]).toBe('while paused');
  });

  it('clears the view only', async () => {
    const service = serviceWith({ ...listening, saving: { ...saveOff, enabled: true } }, mixed);
    open(service);
    await waitFor(() => expect(rows()).toHaveLength(3));
    const asked = service.recordedRequests.length;

    await userEvent.click(screen.getByRole('button', { name: 'Clear' }));

    expect(rows()).toHaveLength(0);
    expect(service.recordedRequests).toHaveLength(asked);
    service.emit(MESSAGE, message(5, { severity: 'error', text: 'after clearing' }));
    await waitFor(() => expect(texts()).toEqual(['after clearing']));
  });
});

describe('Syslog saving to file', () => {
  const saveSwitch = () => screen.getByRole('button', { name: 'Save to file' });
  const savingOn: SaveSettings = { ...saveOff, enabled: true };

  it('turns saving on with the folder shown', async () => {
    const service = serviceWith(listening);
    service.respond(SET_SAVING, (saving: SaveSettings) => ({ ...listening, saving }));
    open(service);
    await waitFor(() => expect(saveSwitch()).toBeEnabled());

    await userEvent.click(saveSwitch());

    expect(service.recordedRequests).toContainEqual({ method: SET_SAVING, params: savingOn });
    expect(await screen.findByRole('textbox', { name: 'Log folder' })).toHaveValue(
      'C:\\Logs\\Syslog',
    );
  });

  it('shows the file being written and its size', async () => {
    open(
      serviceWith({
        ...listening,
        saving: savingOn,
        writing: { name: 'syslog-2026-12-03.log', size: 2_516_582 },
      }),
    );

    expect(await screen.findByText('syslog-2026-12-03.log')).toBeInTheDocument();
    expect(screen.getByText('2.4 MB')).toBeInTheDocument();
  });

  it('changes when a new file starts and how long files are kept', async () => {
    const service = serviceWith({ ...listening, saving: savingOn });
    service.respond(SET_SAVING, (saving: SaveSettings) => ({ ...listening, saving }));
    open(service);
    const newFile = await screen.findByRole('combobox', { name: 'New file' });

    await userEvent.selectOptions(newFile, 'At 10 MB');
    await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Keep' }), 'Forever');

    expect(service.recordedRequests).toContainEqual({
      method: SET_SAVING,
      params: { ...savingOn, new_file: 'at10_mb' },
    });
    expect(service.recordedRequests).toContainEqual({
      method: SET_SAVING,
      params: { ...savingOn, new_file: 'at10_mb', keep_days: null },
    });
  });

  it('picks the folder with Browse', async () => {
    const service = serviceWith({ ...listening, saving: savingOn });
    service.respond(SET_SAVING, (saving: SaveSettings) => ({ ...listening, saving }));
    const window = new FakeWidgetWindow();
    window.setPickedFolder('D:\\Lab logs');
    open(service, window);

    await userEvent.click(await screen.findByRole('button', { name: 'Browse…' }));

    expect(window.recordedFolderPicks).toEqual(['C:\\Logs\\Syslog']);
    expect(service.recordedRequests).toContainEqual({
      method: SET_SAVING,
      params: { ...savingOn, folder: 'D:\\Lab logs' },
    });
  });

  it('takes a typed folder when Enter is pressed, and explains a bad one', async () => {
    const service = serviceWith({ ...listening, saving: savingOn });
    service.respond(SET_SAVING, () => {
      throw new ServiceError('invalid_folder');
    });
    open(service);
    const folder = await screen.findByRole('textbox', { name: 'Log folder' });

    await userEvent.clear(folder);
    await userEvent.type(folder, 'Logs{Enter}');

    expect(service.recordedRequests).toContainEqual({
      method: SET_SAVING,
      params: { ...savingOn, folder: 'Logs' },
    });
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Type a full folder path, like C:\\Logs\\Syslog.',
    );
  });

  it('opens the folder in File Explorer', async () => {
    const window = new FakeWidgetWindow();
    open(serviceWith({ ...listening, saving: savingOn }), window);

    await userEvent.click(await screen.findByRole('button', { name: 'Open folder' }));

    expect(window.recordedOpenedFolders).toEqual(['C:\\Logs\\Syslog']);
  });

  it('says when the folder cannot be written', async () => {
    open(serviceWith({ ...listening, saving: savingOn, save_failed: true }));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Messages can’t be saved here. Check you can write to this folder, or stop and start the receiver.',
    );
  });

  it('asks for the messages only once the account is approved', async () => {
    const service = serviceWith({ ...stopped, running: true }, [message(1, { text: 'Hello' })]);
    service.setPermission('not_approved');
    open(service);
    const asked = () => service.recordedRequests.some((r) => r.method === MESSAGES);
    await waitFor(() =>
      expect(service.recordedRequests.some((r) => r.method === STATE)).toBe(true),
    );
    expect(asked()).toBe(false);

    await userEvent.click(await screen.findByRole('button', { name: 'Approve…' }));

    await waitFor(() => expect(asked()).toBe(true));
    expect(await screen.findByText('Hello')).toBeInTheDocument();
  });
});
