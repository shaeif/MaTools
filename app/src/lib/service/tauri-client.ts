import { invoke } from '@tauri-apps/api/core';
import type { ServiceClient, ServiceStatus } from './client';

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
}
