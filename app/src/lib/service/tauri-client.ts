import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { ServerName, ServiceClient, ServiceStatus } from './client';

/** A MaTools Service event as app/src-tauri/src/relay.rs passes it on. */
type ServiceEvent =
  | { event: 'server.changed'; data: { server: ServerName; running: boolean } }
  | { event: string; data?: unknown };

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

  async runningServers(): Promise<ServerName[]> {
    try {
      return await invoke<ServerName[]>('running_servers');
    } catch {
      return [];
    }
  }

  onServerChanged(listener: (server: ServerName, running: boolean) => void): () => void {
    const stop = listen<ServiceEvent>('service-event', ({ payload }) => {
      if (payload.event === 'server.changed') {
        const { server, running } = payload.data as { server: ServerName; running: boolean };
        listener(server, running);
      }
    });
    return () => {
      stop.then((unlisten) => unlisten());
    };
  }
}
