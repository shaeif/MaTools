// The DHCP Server's state for the small and medium widgets: kept live from
// the service's events, and started or stopped with the saved settings.

import { ServiceError, type ServiceClient } from '../../lib/service/client';
import { text } from '../../lib/text';
import { adapters as readAdapters, onAdaptersChanged, type Adapter } from '../ip-config/adapters';
import {
  dhcpState,
  onDhcpChanged,
  startDhcp,
  startDhcpAnyway,
  stopDhcp,
  type DhcpState,
} from './dhcp';

export class DhcpLive {
  state: DhcpState | undefined = $state();
  adapters: Adapter[] = $state([]);
  busy = $state(false);
  /** Checking for a Foreign DHCP server before starting. */
  starting = $state(false);
  error: string | undefined = $state();

  constructor(private readonly client: ServiceClient) {}

  /** The interface the saved settings serve on. */
  get adapter(): Adapter | undefined {
    const id = this.state?.settings?.adapter_id;
    return this.adapters.find((a) => a.id === id);
  }

  refresh(): void {
    dhcpState(this.client).then(
      (next) => (this.state = next),
      () => {},
    );
    readAdapters(this.client).then(
      (next) => (this.adapters = next),
      () => {},
    );
  }

  /** Follows the service; returns the function that stops following. */
  listen(): () => void {
    const stops = [
      onDhcpChanged(this.client, (next) => (this.state = next)),
      onAdaptersChanged(this.client, (next) => (this.adapters = next)),
      this.client.onServerChanged((name) => {
        if (name === 'dhcp') this.refresh();
      }),
    ];
    return () => stops.forEach((stop) => stop());
  }

  async toggle(): Promise<void> {
    if (!this.state) return;
    const running = this.state.running;
    await this.run(async () => {
      if (running) return stopDhcp(this.client);
      this.starting = true;
      return startDhcp(this.client);
    });
  }

  async startAnyway(): Promise<void> {
    await this.run(() => startDhcpAnyway(this.client));
  }

  private async run(change: () => Promise<DhcpState>): Promise<void> {
    this.busy = true;
    this.error = undefined;
    try {
      this.state = await change();
    } catch (reason) {
      const code = reason instanceof ServiceError ? reason.code : 'other';
      this.error = text.dhcp.errors[code] ?? text.dhcp.errors.other;
    } finally {
      this.busy = false;
      this.starting = false;
    }
  }
}
