// What every IP Config widget size shows live: the adapters, the one the
// technician is looking at, and the Presets. Kept current by the service's
// events; the chosen adapter is remembered across size changes.

import { ServiceError, type ServiceClient } from '../../lib/service/client';
import { adapters as readAdapters, onAdaptersChanged, type Adapter } from './adapters';
import { onPresetsChanged, presets as readPresets, type Preset } from './presets';

const CHOSEN = 'ip-config.adapter';

/** Called after new adapters arrive, with the chosen one and whether the choice changed. */
type OnShow = (chosen: Adapter | undefined, choiceChanged: boolean) => void;

export class IpConfigLive {
  /** `undefined` until the service first answers. */
  adapters: Adapter[] | undefined = $state();
  /** The service answered with an error other than not running. */
  failed = $state(false);
  presets: Preset[] = $state([]);
  chosenId: string | undefined = $state();
  readonly chosen: Adapter | undefined = $derived(
    this.adapters?.find((a) => a.id === this.chosenId) ?? this.adapters?.[0],
  );

  private client: ServiceClient;
  private memory: Map<string, unknown>;
  private onShow: OnShow | undefined;

  constructor(client: ServiceClient, memory: Map<string, unknown>, onShow?: OnShow) {
    this.client = client;
    this.memory = memory;
    this.onShow = onShow;
    this.chosenId = memory.get(CHOSEN) as string | undefined;
  }

  /** Shows new adapters, keeping the chosen one while it exists. */
  show(next: Adapter[]): void {
    this.adapters = next;
    this.failed = false;
    let changed = false;
    if (!next.some((a) => a.id === this.chosenId)) {
      // Start on the adapter that reaches a network (link and a gateway),
      // not a virtual switch.
      const start =
        next.find((a) => a.connected && a.gateway) ?? next.find((a) => a.connected) ?? next[0];
      this.chosenId = start?.id;
      changed = true;
    }
    this.onShow?.(
      next.find((a) => a.id === this.chosenId),
      changed,
    );
  }

  choose(id: string): void {
    this.chosenId = id;
    this.memory.set(CHOSEN, id);
  }

  /** Follows the service's changes. Call from onMount; returns the clean-up. */
  listen(): () => void {
    const stopAdapters = onAdaptersChanged(this.client, (next) => this.show(next));
    const stopPresets = onPresetsChanged(this.client, (next) => (this.presets = next));
    return () => {
      stopAdapters();
      stopPresets();
    };
  }

  /** Reads everything again. Call each time the service (re)connects. */
  refresh(): void {
    readAdapters(this.client).then(
      (next) => this.show(next),
      (reason) => {
        if (!(reason instanceof ServiceError && reason.code === 'not_running')) this.failed = true;
      },
    );
    readPresets(this.client).then(
      (next) => (this.presets = next),
      () => {},
    );
  }
}
