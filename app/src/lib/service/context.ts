import { getContext, setContext } from 'svelte';
import type { ServiceClient } from './client';

const KEY = Symbol('service-client');

/** Called once by the root component (App.svelte) or a test. */
export function provideServiceClient(client: ServiceClient): void {
  setContext(KEY, client);
}

/** Used by any widget screen that talks to the service. */
export function useServiceClient(): ServiceClient {
  const client = getContext<ServiceClient | undefined>(KEY);
  if (!client) throw new Error('No ServiceClient provided');
  return client;
}

/** The context map tests pass to render() to supply a client. */
export function serviceClientContext(client: ServiceClient): Map<symbol, unknown> {
  return new Map([[KEY, client]]);
}
