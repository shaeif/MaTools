// File Server (TFTP, FTP, SFTP or HTTP): its settings, state and transfers.
// Mirrors crates/protocol/src/tftp.rs. It began as the TFTP Server, so its
// requests and events are still named tftp.

import type { ServiceClient } from '../../lib/service/client';

export const DEFAULT_ROOT = 'C:\\TFTP';

export type FileProtocol = 'tftp' | 'ftp' | 'sftp' | 'http';

export const PROTOCOLS: FileProtocol[] = ['tftp', 'ftp', 'sftp', 'http'];

/** Where clients connect. */
export const PORTS: Record<FileProtocol, string> = {
  tftp: 'UDP 69',
  ftp: 'TCP 21',
  sftp: 'TCP 22',
  http: 'TCP 80',
};

export interface TftpSettings {
  adapter_id: string;
  root: string;
  allow_uploads: boolean;
  allow_overwrite: boolean;
  protocol: FileProtocol;
  /** FTP, SFTP and HTTP; empty lets anyone sign in. */
  user_name: string;
  password: string;
}

export type TransferDirection = 'download' | 'upload';
export type TransferStatus = 'active' | 'done' | 'failed';

export interface Transfer {
  id: number;
  client: string;
  file: string;
  direction: TransferDirection;
  size: number | null;
  transferred: number;
  status: TransferStatus;
  error: string | null;
  started_at: number;
}

export interface TftpState {
  running: boolean;
  settings: TftpSettings | null;
  address: string | null;
  /** SFTP: the server key's fingerprint, `SHA256:…`. */
  host_key: string | null;
  /** Newest first. */
  transfers: Transfer[];
}

export const STATE = 'tftp.state';
export const SAVE_SETTINGS = 'tftp.save_settings';
export const START = 'tftp.start';
export const STOP = 'tftp.stop';
export const CHANGED = 'tftp.changed';
export const TRANSFER = 'tftp.transfer';

export function tftpState(client: ServiceClient): Promise<TftpState> {
  return client.request<TftpState>(STATE);
}

export function saveSettings(client: ServiceClient, settings: TftpSettings): Promise<TftpState> {
  return client.request<TftpState>(SAVE_SETTINGS, settings);
}

export function startTftp(client: ServiceClient): Promise<TftpState> {
  return client.request<TftpState>(START);
}

export function stopTftp(client: ServiceClient): Promise<TftpState> {
  return client.request<TftpState>(STOP);
}

export function onTftpChanged(
  client: ServiceClient,
  listener: (state: TftpState) => void,
): () => void {
  return client.onEvent((event, data) => {
    if (event === CHANGED) listener(data as TftpState);
  });
}

export function onTransfer(
  client: ServiceClient,
  listener: (transfer: Transfer) => void,
): () => void {
  return client.onEvent((event, data) => {
    if (event === TRANSFER) listener(data as Transfer);
  });
}

/** `transfers` with `transfer` updated or added at the top. */
export function withTransfer(transfers: Transfer[], transfer: Transfer): Transfer[] {
  return transfers.some((t) => t.id === transfer.id)
    ? transfers.map((t) => (t.id === transfer.id ? transfer : t))
    : [transfer, ...transfers].slice(0, 20);
}

/** `2.4 MB`, `12 KB`, `512 B`. */
export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
  return `${(bytes / 1024 / 1024 / 1024).toFixed(2)} GB`;
}
