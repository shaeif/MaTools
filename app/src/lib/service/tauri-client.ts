import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import {
  ServiceError,
  type ApprovalResult,
  type ServerName,
  type ServiceClient,
  type ServiceStatus,
} from './client';

/** A MaTools Service event as app/src-tauri/src/relay.rs passes it on. */
type ServiceEvent = { event: string; data?: unknown };

/** The real client: each method calls a Tauri command in app/src-tauri/src/commands.rs. */
export class TauriServiceClient implements ServiceClient {
  async status(): Promise<ServiceStatus> {
    try {
      return await invoke<ServiceStatus>('service_status');
    } catch {
      return { state: 'not_running' };
    }
  }

  async startService(): Promise<boolean> {
    try {
      return await invoke<boolean>('start_service');
    } catch {
      return false;
    }
  }

  async approveAccount(): Promise<ApprovalResult> {
    try {
      return await invoke<ApprovalResult>('approve_account');
    } catch {
      return 'failed';
    }
  }

  async runningServers(): Promise<ServerName[]> {
    try {
      return await invoke<ServerName[]>('running_servers');
    } catch {
      return [];
    }
  }

  onServerChanged(listener: (server: ServerName, running: boolean) => void): () => void {
    return this.onEvent((event, data) => {
      if (event === 'server.changed') {
        const { server, running } = data as {
          server: ServerName;
          running: boolean;
        };
        listener(server, running);
      }
    });
  }

  async request<T>(method: string, params?: unknown): Promise<T> {
    try {
      return await invoke<T>('service_request', {
        request: params === undefined ? { method } : { method, params },
      });
    } catch (error) {
      const failed = error as { code?: string; detail?: string };
      throw new ServiceError(failed?.code ?? 'failed', failed?.detail ?? String(error));
    }
  }

  onEvent(listener: (event: string, data: unknown) => void): () => void {
    const stop = listen<ServiceEvent>('service-event', ({ payload }) => {
      listener(payload.event, payload.data);
    });
    return () => {
      stop.then((unlisten) => unlisten());
    };
  }
}
