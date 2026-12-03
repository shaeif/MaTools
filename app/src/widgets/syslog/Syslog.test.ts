import { describe, expect, it } from 'vitest';
import { screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { ServiceError } from '../../lib/service/client';
import { FakeServiceClient } from '../../lib/service/fake-client';
import { renderWidgetWindow } from '../../test/render-widget';
import { ADAPTERS, type Adapter } from '../ip-config/adapters';
import { tools } from '../registry';
import {
  MESSAGE,
  MESSAGES,
  START,
  STATE,
  STOP,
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

const stopped: SyslogState = { running: false, adapter_id: null, address: null };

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

function open(service: FakeServiceClient) {
  return renderWidgetWindow(tools.syslog, 'large', { service });
}

const rows = () =>
  [...screen.getByRole('log', { name: 'Messages' }).querySelectorAll('.row')].map((row) =>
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
      serviceWith({ running: true, adapter_id: '{W}', address: '192.168.1.12' }, [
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
    const service = serviceWith({ running: true, adapter_id: '{W}', address: '192.168.1.12' }, [
      message(1, { text: 'first' }),
    ]);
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
    const service = serviceWith({ running: true, adapter_id: '{W}', address: '192.168.1.12' });
    service.respond(STOP, { ...stopped, adapter_id: '{W}' });
    open(service);
    await waitFor(() => expect(receiverSwitch()).toHaveAttribute('aria-pressed', 'true'));

    await userEvent.click(receiverSwitch());

    expect(service.recordedRequests).toContainEqual({ method: STOP });
    await waitFor(() => expect(receiverSwitch()).toHaveAttribute('aria-pressed', 'false'));
  });

  it('starts on the adapter it listened on last time', async () => {
    const service = serviceWith({ ...stopped, adapter_id: '{L}' });
    service.respond(START, { running: true, adapter_id: '{L}', address: '10.0.50.1' });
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
    const service = serviceWith({ running: true, adapter_id: '{W}', address: '192.168.1.12' });
    service.respond(START, { running: true, adapter_id: '{L}', address: '10.0.50.1' });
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
    const service = serviceWith({ running: true, adapter_id: '{W}', address: '192.168.1.12' });
    open(service);
    await waitFor(() => expect(receiverSwitch()).toHaveAttribute('aria-pressed', 'true'));

    service.respond(STATE, { ...stopped, adapter_id: '{W}' });
    service.setServerRunning('syslog', false);

    await waitFor(() => expect(receiverSwitch()).toHaveAttribute('aria-pressed', 'false'));
  });
});
