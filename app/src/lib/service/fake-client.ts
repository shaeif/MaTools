import {
  ServiceError,
  type ApprovalResult,
  type Permission,
  type ServerName,
  type ServiceClient,
  type ServiceStatus,
} from './client';

type Answer = (params: unknown) => unknown;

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
  private eventListeners = new Set<(event: string, data: unknown) => void>();
  private answers = new Map<string, Answer>();
  /** Every request the screen sent, in order. */
  recordedRequests: { method: string; params?: unknown }[] = [];
  /** How many times the screen asked for the status. */
  statusRequests = 0;
  /** How many times the screen asked to start the service. */
  recordedStarts = 0;
  /** How many times the screen asked an administrator to approve the account. */
  recordedApprovals = 0;
  private approvalResult: ApprovalResult = 'approved';

  constructor(status: ServiceStatus = { state: 'connected', version: '0.0.0' }) {
    this.currentStatus = status;
  }

  /** Pretends the service is running with this version. */
  setRunning(version: string): void {
    this.currentStatus = { state: 'connected', version };
  }

  /** Pretends this account may change this much (the service is running). */
  setPermission(permission: Permission): void {
    const version =
      this.currentStatus.state === 'not_running' ? '0.0.0' : this.currentStatus.version;
    this.currentStatus = { state: 'connected', version, permission };
  }

  /**
   * How asking for approval ends; `approved` (the default) also makes the
   * account approved.
   */
  setApprovalResult(result: ApprovalResult): void {
    this.approvalResult = result;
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

  /**
   * How the service answers `method`: with `reply` as is, or with what the
   * function returns (or resolves to) for the request's params (throw a ServiceError to
   * refuse). Unscripted methods are refused with `unknown_method`.
   */
  respond(method: string, reply: unknown): void {
    this.answers.set(method, typeof reply === 'function' ? (reply as Answer) : () => reply);
  }

  /** Pretends the service sent an event. */
  emit(event: string, data?: unknown): void {
    for (const listener of this.eventListeners) listener(event, data);
  }

  async request<T>(method: string, params?: unknown): Promise<T> {
    this.recordedRequests.push(
      params === undefined ? { method } : { method, params: JSON.parse(JSON.stringify(params)) },
    );
    if (this.currentStatus.state === 'not_running') throw new ServiceError('not_running');
    const answer = this.answers.get(method);
    if (!answer) throw new ServiceError('unknown_method', method);
    // Through JSON, as the real client's messages go.
    const reply = await answer(
      params === undefined ? undefined : JSON.parse(JSON.stringify(params)),
    );
    return (reply === undefined ? undefined : JSON.parse(JSON.stringify(reply))) as T;
  }

  onEvent(listener: (event: string, data: unknown) => void): () => void {
    this.eventListeners.add(listener);
    return () => this.eventListeners.delete(listener);
  }

  async status(): Promise<ServiceStatus> {
    this.statusRequests += 1;
    return this.currentStatus;
  }

  async approveAccount(): Promise<ApprovalResult> {
    this.recordedApprovals += 1;
    if (this.approvalResult === 'approved') this.setPermission('approved');
    return this.approvalResult;
  }

  async startService(): Promise<boolean> {
    this.recordedStarts += 1;
    if (this.startWorks) this.setRunning('0.0.0');
    return this.startWorks;
  }
}
