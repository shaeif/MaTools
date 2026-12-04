// The adapters and their traffic, kept live from the service's events. The
// large and small Traffic widgets share it, so they show the same numbers;
// the watched adapter is remembered across size changes.

import type { ServiceClient } from '../../lib/service/client';
import { adapters, onAdaptersChanged, type Adapter } from '../ip-config/adapters';
import { firstChoice, onSample, trafficState, withSample, type AdapterTraffic } from './traffic';

const CHOSEN = 'traffic.adapter';

export class TrafficLive {
  adapters: Adapter[] = $state([]);
  /** By adapter id. */
  traffic: Record<string, AdapterTraffic> = $state({});
  chosenId: string | undefined = $state();
  /** The watched adapter: the chosen one while it exists, else the best guess. */
  readonly adapter: Adapter | undefined = $derived(
    this.adapters.find((a) => a.id === this.chosenId) ?? firstChoice(this.adapters),
  );
  readonly watched: AdapterTraffic | undefined = $derived(
    this.adapter ? this.traffic[this.adapter.id] : undefined,
  );

  constructor(
    private readonly client: ServiceClient,
    private readonly memory: Map<string, unknown> = new Map(),
  ) {
    this.chosenId = memory.get(CHOSEN) as string | undefined;
  }

  choose(id: string): void {
    this.chosenId = id;
    this.memory.set(CHOSEN, id);
  }

  /** Reads the adapters and the last minute again, e.g. once connected. */
  refresh(): void {
    adapters(this.client).then(
      (next) => (this.adapters = next),
      () => {},
    );
    trafficState(this.client).then(
      (state) => (this.traffic = Object.fromEntries(state.adapters.map((a) => [a.adapter_id, a]))),
      () => {},
    );
  }

  /** Follows the service; returns the function that stops following. */
  listen(): () => void {
    const stopSamples = onSample(
      this.client,
      (samples) => (this.traffic = withSample(this.traffic, samples)),
    );
    const stopAdapters = onAdaptersChanged(this.client, (next) => (this.adapters = next));
    return () => {
      stopSamples();
      stopAdapters();
    };
  }
}
