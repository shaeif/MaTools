// The Wi-Fi state, kept live from the service's events. Every Wi-Fi widget
// size uses it.

import { ServiceError, type ServiceClient } from '../../lib/service/client';
import { onChanged, wifiState, type WifiState } from './wifi';

export class WifiLive {
  /** `undefined` until the service first answers. */
  state: WifiState | undefined = $state();
  /** The service answered with an error other than not running. */
  failed = $state(false);

  constructor(private readonly client: ServiceClient) {}

  show(next: WifiState): void {
    this.state = next;
    this.failed = false;
  }

  /** Reads the Wi-Fi again. Call each time the service (re)connects. */
  refresh(): void {
    wifiState(this.client).then(
      (next) => this.show(next),
      (reason) => {
        if (!(reason instanceof ServiceError && reason.code === 'not_running')) this.failed = true;
      },
    );
  }

  /** Follows the service's changes. Call from onMount; returns the clean-up. */
  listen(): () => void {
    return onChanged(this.client, (next) => this.show(next));
  }
}
