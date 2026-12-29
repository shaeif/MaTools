// The Wi-Fi state, kept live from the service's events. Every Wi-Fi widget
// size uses it.

import { untrack } from 'svelte';
import { ServiceError, type ServiceClient } from '../../lib/service/client';
import { onChanged, wifiState, type WifiState } from './wifi';

/** Reading the Wi-Fi takes a moment; much longer means a question is open. */
const WAITING_AFTER_MS = 1_500;
const RETRY_MS = 3_000;

export class WifiLive {
  /** `undefined` until the service first answers. */
  state: WifiState | undefined = $state();
  /** The service answered with an error other than not running. */
  failed = $state(false);
  /** Windows doesn't let MaTools use the location, so not the Wi-Fi either. */
  denied = $state(false);
  /** No answer for a while: Windows is likely asking the user. */
  waiting = $state(false);
  private listening = false;
  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor(private readonly client: ServiceClient) {}

  show(next: WifiState): void {
    this.state = next;
    this.failed = false;
    this.denied = false;
  }

  /** Reads the Wi-Fi again. Call each time the service (re)connects. */
  refresh(): void {
    clearTimeout(this.timer);
    // Untracked: widgets call this from an effect, which what is read here
    // would otherwise run again.
    if (untrack(() => !this.state && !this.denied)) {
      this.timer = setTimeout(() => (this.waiting = true), WAITING_AFTER_MS);
    }
    wifiState(this.client)
      .then(
        (next) => this.show(next),
        (reason) => {
          const code = reason instanceof ServiceError ? reason.code : 'other';
          this.denied = code === 'location_denied';
          this.failed = !this.denied && code !== 'not_running';
        },
      )
      .finally(() => {
        clearTimeout(this.timer);
        this.waiting = false;
        // Allowed in Windows' settings meanwhile? Nothing else would tell.
        if (this.denied && this.listening) {
          this.timer = setTimeout(() => this.refresh(), RETRY_MS);
        }
      });
  }

  /** Follows the service's changes. Call from onMount; returns the clean-up. */
  listen(): () => void {
    this.listening = true;
    const stop = onChanged(this.client, (next) => this.show(next));
    return () => {
      this.listening = false;
      clearTimeout(this.timer);
      stop();
    };
  }
}
