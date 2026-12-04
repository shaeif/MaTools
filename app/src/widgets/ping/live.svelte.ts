// The pinged targets, kept live from the service's events. The large and
// small Ping widgets share it, so they always agree.

import type { ServiceClient } from '../../lib/service/client';
import { CHANGED, RESULT, pingState, type PingState, type PingTarget } from './ping';

export class PingLive {
  state: PingState | undefined = $state();

  constructor(private readonly client: ServiceClient) {}

  refresh(): void {
    pingState(this.client).then(
      (next) => (this.state = next),
      () => {},
    );
  }

  /** Follows the service; returns the function that stops following. */
  listen(): () => void {
    return this.client.onEvent((event, data) => {
      if (event === CHANGED) this.state = data as PingState;
      if (event === RESULT && this.state) {
        const target = data as PingTarget;
        this.state = {
          ...this.state,
          targets: this.state.targets.map((t) => (t.id === target.id ? target : t)),
        };
      }
    });
  }
}
