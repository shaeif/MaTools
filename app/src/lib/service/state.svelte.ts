import { getContext, setContext } from 'svelte';
import type { ServiceStatus } from './client';

const KEY = Symbol('service-state');

/**
 * What the widget window last heard from the MaTools Service. WidgetHost
 * keeps it up to date; screens read it with `useServiceState()`.
 */
export class ServiceState {
  /** `undefined` until the first answer. */
  status: ServiceStatus | undefined = $state();

  /**
   * Whether every change this widget's tool makes needs an approved
   * account (`approval: 'all'` in its registry entry).
   */
  readonly allChangesNeedApproval: boolean;

  constructor(status?: ServiceStatus, allChangesNeedApproval = false) {
    this.status = status;
    this.allChangesNeedApproval = allChangesNeedApproval;
  }

  /** MaTools runs without its service: the Microsoft Store version (ADR 0007). */
  get inApp(): boolean {
    return this.status?.state === 'connected' && this.status.inApp === true;
  }

  /**
   * Whether this Windows account still needs an administrator's approval
   * before the service changes the PC for it (ADR 0005).
   */
  get needsApproval(): boolean {
    return this.status?.state === 'connected' && this.status.permission === 'not_approved';
  }

  /**
   * Whether screens may send changes. False while the service is not
   * running or is a different version from the app, and, in a tool whose
   * every change changes the PC, while the account needs approval: disable
   * Apply, Start, Save and the like when this is false.
   */
  get canChange(): boolean {
    if (this.status?.state !== 'connected') return false;
    return !(this.allChangesNeedApproval && this.needsApproval);
  }
}

export function provideServiceState(state: ServiceState): void {
  setContext(KEY, state);
}

/** Used by any widget screen that shows the service state or makes changes. */
export function useServiceState(): ServiceState {
  const state = getContext<ServiceState | undefined>(KEY);
  if (!state) throw new Error('No ServiceState provided');
  return state;
}

/** The context entry tests pass to render() to supply a service state. */
export function serviceStateContext(state: ServiceState): [symbol, unknown] {
  return [KEY, state];
}
