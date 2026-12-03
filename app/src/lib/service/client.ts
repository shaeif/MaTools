// What widget screens can ask of the MaTools Service.
//
// Screens never call Tauri directly: they get a ServiceClient from context
// (see ./context.ts). The real one (./tauri-client.ts) goes through the Rust
// side of the app; tests use FakeServiceClient (./fake-client.ts).

/** Whether the desktop app can reach the MaTools Service. */
export type ServiceStatus =
  | { state: 'connected'; version: string }
  | { state: 'not_running' }
  /** The service speaks a different protocol version: changes are blocked. */
  | { state: 'version_mismatch'; version: string; appVersion: string };

/** A server the MaTools Service can run. Mirrors `Server` in crates/protocol. */
export type ServerName = 'dhcp' | 'tftp' | 'syslog' | 'neighbors' | 'iperf';

export interface ServiceClient {
  /** Asks the service for its status. Never rejects: an unreachable service is `not_running`. */
  status(): Promise<ServiceStatus>;
  /** Asks Windows to start the MaTools Service. Resolves `false` if it could not. */
  startService(): Promise<boolean>;
  /** The servers running now. Never rejects: an unreachable service runs none. */
  runningServers(): Promise<ServerName[]>;
  /**
   * Calls `listener` whenever a server starts or stops. Returns a function
   * that stops listening.
   */
  onServerChanged(listener: (server: ServerName, running: boolean) => void): () => void;
}
