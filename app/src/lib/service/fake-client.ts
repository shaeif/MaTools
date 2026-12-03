import type { ServerName, ServiceClient, ServiceStatus } from './client';

/**
 * A scriptable stand-in for the MaTools Service, for widget screen tests.
 *
 * Set the scene with `set...` methods; read what the screen asked for from
 * the `recorded...` fields.
 */
export class FakeServiceClient implements ServiceClient {
  private currentStatus: ServiceStatus;
  private startWorks = true;
  private running = new Set<ServerName>();
  private serverListeners = new Set<(server: ServerName, running: boolean) => void>();
  /** How many times the screen asked for the status. */
  statusRequests = 0;
  /** How many times the screen asked to start the service. */
  recordedStarts = 0;

  constructor(status: ServiceStatus = { state: 'connected', version: '0.0.0' }) {
    this.currentStatus = status;
  }

  /** Pretends the service is running with this version. */
  setRunning(version: string): void {
    this.currentStatus = { state: 'connected', version };
  }

  /** Pretends the service is stopped. */
  setStopped(): void {
    this.currentStatus = { state: 'not_running' };
  }

  /** Whether `startService()` succeeds (it then reports the service running). */
  setStartWorks(works: boolean): void {
    this.startWorks = works;
  }

  /** Pretends a server started or stopped, telling every listener. */
  setServerRunning(server: ServerName, running: boolean): void {
    if (running) this.running.add(server);
    else this.running.delete(server);
    for (const listener of this.serverListeners) listener(server, running);
  }

  async runningServers(): Promise<ServerName[]> {
    return [...this.running];
  }

  onServerChanged(listener: (server: ServerName, running: boolean) => void): () => void {
    this.serverListeners.add(listener);
    return () => this.serverListeners.delete(listener);
  }

  async status(): Promise<ServiceStatus> {
    this.statusRequests += 1;
    return this.currentStatus;
  }

  async startService(): Promise<boolean> {
    this.recordedStarts += 1;
    if (this.startWorks) this.setRunning('0.0.0');
    return this.startWorks;
  }
}
