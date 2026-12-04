// Neighbor Discovery's state, kept live from the service's events. The
// large and small widgets share it.

import type { ServiceClient } from '../../lib/service/client';
import { neighborsState, onChanged, type NeighborsState } from './neighbors';

export class NeighborsLive {
  state: NeighborsState | null = $state(null);
  /** Why the state could not be read. */
  failed: string | undefined = $state();

  constructor(private readonly client: ServiceClient) {}

  refresh(): void {
    neighborsState(this.client).then(
      (next) => {
        this.state = next;
        this.failed = undefined;
      },
      (reason) => (this.failed = String(reason)),
    );
  }

  set(next: NeighborsState): void {
    this.state = next;
  }

  listen(): () => void {
    return onChanged(this.client, (next) => (this.state = next));
  }
}
