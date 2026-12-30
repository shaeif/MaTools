// The packets in view: those the display filter lets through, kept up with
// a running capture. The service holds them all; this holds a stretch.

import { ServiceError, type ServiceClient } from '../../lib/service/client';
import { packets, type CaptureState, type Packet } from './capture';

/** Rows held while following the newest packets. */
const FOLLOWING = 1000;

export class PacketList {
  rows: Packet[] = $state.raw([]);
  /** How many packets the filter lets through. */
  matching = $state(0);
  /** What is wrong with the display filter. */
  wrong: string | undefined = $state();
  /** The view stays at the newest packets. */
  following = $state(true);
  /** When the first packet passed, for times since the start. */
  start_us: number | undefined = $state();

  private filter = '';
  private run = -1;
  private busy = false;
  private again = false;
  /** Counts fresh starts, so an answer from before one is ignored. */
  private round = 0;

  constructor(private readonly client: ServiceClient) {}

  get hasOlder(): boolean {
    return this.matching > this.rows.length;
  }

  /** Shows what this filter lets through. */
  setFilter(filter: string): void {
    if (filter === this.filter) return;
    this.filter = filter;
    this.fresh();
    void this.update();
  }

  /** The capture went on, or other packets took its place. */
  changed(state: CaptureState): void {
    if (state.run !== this.run) {
      this.run = state.run;
      this.start_us = undefined;
      this.fresh();
    }
    void this.update();
  }

  private fresh(): void {
    this.round += 1;
    this.rows = [];
    this.matching = 0;
    this.wrong = undefined;
    this.following = true;
  }

  /** Gets the packets since the last one shown, one request at a time. */
  async update(): Promise<void> {
    if (this.busy) {
      this.again = true;
      return;
    }
    this.busy = true;
    try {
      do {
        this.again = false;
        await this.next();
      } while (this.again);
    } finally {
      this.busy = false;
    }
  }

  private async next(): Promise<void> {
    const round = this.round;
    const last = this.rows.at(-1)?.id ?? 0;
    try {
      if (this.start_us === undefined) {
        const first = await packets(this.client, {
          after: 0,
          before: 2,
          filter: '',
        });
        if (round === this.round) this.start_us = first.packets[0]?.time_us;
      }
      const reply = await packets(this.client, {
        after: last,
        filter: this.filter,
      });
      if (round !== this.round) {
        this.again = true;
        return;
      }
      this.wrong = undefined;
      if (reply.packets.length === 0) return;
      this.matching += reply.matching;
      // More came than fit in a reply: go on from the newest ones, the
      // others can be asked for.
      const rows =
        reply.matching > reply.packets.length ? reply.packets : [...this.rows, ...reply.packets];
      this.rows = this.following ? rows.slice(-FOLLOWING) : rows;
    } catch (reason) {
      if (round !== this.round) return;
      if (reason instanceof ServiceError && reason.code === 'bad_display_filter') {
        this.wrong = reason.detail;
      }
    }
  }

  /** Adds the packets before the first one shown. */
  async older(): Promise<void> {
    const round = this.round;
    const before = this.rows[0]?.id;
    if (before === undefined) return;
    this.following = false;
    const reply = await packets(this.client, {
      after: 0,
      before,
      filter: this.filter,
    });
    if (round !== this.round || this.rows[0]?.id !== before) return;
    this.rows = [...reply.packets, ...this.rows];
    // The oldest are let go of as a capture goes on.
    if (reply.matching <= reply.packets.length) this.matching = this.rows.length;
  }
}
