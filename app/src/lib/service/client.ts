// What widget screens can ask of the MaTools Service.
//
// Screens never call Tauri directly: they get a ServiceClient from context
// (see ./context.ts). The real one (./tauri-client.ts) goes through the Rust
// side of the app; tests use FakeServiceClient (./fake-client.ts).

/**
 * What this Windows account may have the service change (ADR 0005).
 * Mirrors `Permission` in crates/protocol/src/service.rs.
 */
export type Permission = 'administrator' | 'approved' | 'not_approved';

/** How asking an administrator to approve this account ended. */
export type ApprovalResult = 'approved' | 'cancelled' | 'failed';

/** Whether the desktop app can reach the MaTools Service. */
export type ServiceStatus =
  /** `permission` is missing from services before 0.2.11 (any account could change the PC). */
  /** `inApp`: MaTools runs without its service, and Windows asks before each change (ADR 0007). */
  | { state: 'connected'; version: string; permission?: Permission; inApp?: boolean }
  | { state: 'not_running' }
  /** The service speaks a different protocol version: changes are blocked. */
  | { state: 'version_mismatch'; version: string; appVersion: string };

/** A server the MaTools Service can run. Mirrors `Server` in crates/protocol. */
export type ServerName = 'dhcp' | 'tftp' | 'syslog' | 'neighbors' | 'iperf' | 'capture';

/**
 * The service could not carry out a request. `code` is stable and
 * machine-readable (`not_running`, `adapters_unavailable`, …): map it to
 * text from the catalogue; `detail` is for the log.
 */
export class ServiceError extends Error {
  constructor(
    readonly code: string,
    readonly detail = '',
  ) {
    super(`${code}: ${detail}`);
    this.name = 'ServiceError';
  }
}

export interface ServiceClient {
  /** Asks the service for its status. Never rejects: an unreachable service is `not_running`. */
  status(): Promise<ServiceStatus>;
  /** Asks Windows to start the MaTools Service. Resolves `false` if it could not. */
  startService(): Promise<boolean>;
  /**
   * Asks an administrator, through Windows' own prompt, to approve this
   * account for changes. Never rejects. Ask `status()` afterwards: it says
   * whether the account may now change the PC.
   */
  approveAccount(): Promise<ApprovalResult>;
  /** The servers running now. Never rejects: an unreachable service runs none. */
  runningServers(): Promise<ServerName[]>;
  /**
   * Calls `listener` whenever a server starts or stops. Returns a function
   * that stops listening.
   */
  onServerChanged(listener: (server: ServerName, running: boolean) => void): () => void;
  /**
   * Sends one request to the service (`method` as in crates/protocol, e.g.
   * `ip_config.adapters`) and resolves with its reply's data. Rejects with a
   * ServiceError. Each tool wraps the calls it uses in typed functions.
   */
  request<T>(method: string, params?: unknown): Promise<T>;
  /**
   * Calls `listener` with every event the service sends (`event` as in
   * crates/protocol). Returns a function that stops listening.
   */
  onEvent(listener: (event: string, data: unknown) => void): () => void;
}
