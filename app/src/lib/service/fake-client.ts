import type { ServiceClient, ServiceStatus } from './client';

/**
 * A scriptable stand-in for the MaTools Service, for widget screen tests.
 *
 * Set the scene with `set...` methods; read what the screen asked for from
 * the `recorded...` fields.
 */
export class FakeServiceClient implements ServiceClient {
  private currentStatus: ServiceStatus;
  private startWorks = true;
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
