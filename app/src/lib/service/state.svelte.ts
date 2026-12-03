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

  constructor(status?: ServiceStatus) {
    this.status = status;
  }

  /**
   * Whether screens may send changes. False while the service is not
   * running or is a different version from the app: disable Apply, Start,
   * Save and the like when this is false.
   */
  get canChange(): boolean {
    return this.status?.state === 'connected';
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
