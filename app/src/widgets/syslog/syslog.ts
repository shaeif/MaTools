// Syslog: the receiver on UDP 514 and the messages it gets. Mirrors
// crates/protocol/src/syslog.rs.

import type { ServiceClient } from '../../lib/service/client';

export const PORT = 514;

export type Severity =
  'emergency' | 'alert' | 'critical' | 'error' | 'warning' | 'notice' | 'info' | 'debug';

export interface SyslogMessage {
  /** Counts up from 1 while the service runs. */
  id: number;
  /** When it arrived, in milliseconds since 1970. */
  received_at: number;
  from: string;
  /** The name the device gave, or its address. */
  device: string;
  severity: Severity;
  facility: number;
  text: string;
}

export interface SyslogState {
  running: boolean;
  /** The adapter it listens on, or will when started; `null` if none chosen yet. */
  adapter_id: string | null;
  /** The address it listens on, while running. */
  address: string | null;
}

export const STATE = 'syslog.state';
export const START = 'syslog.start';
export const STOP = 'syslog.stop';
export const MESSAGES = 'syslog.messages';
export const MESSAGE = 'syslog.message';

export function syslogState(client: ServiceClient): Promise<SyslogState> {
  return client.request<SyslogState>(STATE);
}

export function startSyslog(client: ServiceClient, adapterId: string): Promise<SyslogState> {
  return client.request<SyslogState>(START, { adapter_id: adapterId });
}

export function stopSyslog(client: ServiceClient): Promise<SyslogState> {
  return client.request<SyslogState>(STOP);
}

export async function syslogMessages(client: ServiceClient): Promise<SyslogMessage[]> {
  return (await client.request<{ messages: SyslogMessage[] }>(MESSAGES)).messages;
}

export function onSyslogMessage(
  client: ServiceClient,
  listener: (message: SyslogMessage) => void,
): () => void {
  return client.onEvent((event, data) => {
    if (event === MESSAGE) listener(data as SyslogMessage);
  });
}

/** `16:42:07`, in this PC's time zone. */
export function formatTime(milliseconds: number): string {
  const time = new Date(milliseconds);
  return [time.getHours(), time.getMinutes(), time.getSeconds()]
    .map((n) => String(n).padStart(2, '0'))
    .join(':');
}

/** How a severity looks: its badge colour group. */
export function severityTone(severity: Severity): 'bad' | 'warn' | 'notice' | 'plain' {
  switch (severity) {
    case 'emergency':
    case 'alert':
    case 'critical':
    case 'error':
      return 'bad';
    case 'warning':
      return 'warn';
    case 'notice':
      return 'notice';
    default:
      return 'plain';
  }
}
