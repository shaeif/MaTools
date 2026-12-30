<script lang="ts">
  // What the packets are made of: problems, traffic over time, protocols,
  // conversations and endpoints. Follows a running capture.
  import { text } from '../../lib/text';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import {
    addressFilter,
    formatBytes,
    formatDuration,
    statistics,
    streamFilter,
    type CaptureState,
    type Note,
    type Statistics,
    type Stream,
  } from './capture';

  interface Props {
    filter: string;
    state: CaptureState | undefined;
    onfollow: (stream: Stream) => void;
    onfilter: (filter: string) => void;
  }
  let { filter, state: capture, onfollow, onfilter }: Props = $props();

  /** How often they are worked out again during a capture. */
  const EVERY_MS = 2000;
  const NOTE_FILTERS: Record<Note, string> = {
    retransmission: 'tcp.analysis.retransmission',
    out_of_order: 'tcp.analysis.out_of_order',
    missing_before: 'tcp.analysis.lost_segment',
    duplicate_ack: 'tcp.analysis.duplicate_ack',
    zero_window: 'tcp.analysis.zero_window',
    keep_alive: 'tcp.analysis.keep_alive',
    reset: 'tcp.flags.reset == 1',
  };

  const t = text.capture.statistics;
  const names = text.capture.notes;
  const client = useServiceClient();
  const service = useServiceState();
  let now: Statistics | undefined = $state.raw();

  const run = $derived(capture?.run ?? 0);
  const running = $derived(capture?.running ?? false);
  const most = $derived(Math.max(1, ...(now?.over_time.map((step) => step.bytes) ?? [])));
  const share = (bytes: number) => (now && now.bytes > 0 ? (bytes / now.bytes) * 100 : 0);

  $effect(() => {
    if (!service.canChange || run === 0) {
      now = undefined;
      return;
    }
    const wanted = filter;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const look = async () => {
      try {
        const next = await statistics(client, wanted);
        if (!stopped) now = next;
      } catch {
        // The filter is being typed; the list says what is wrong with it.
      }
      if (!stopped && running) timer = setTimeout(look, EVERY_MS);
    };
    timer = setTimeout(look, 300);
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  });
</script>

<div class="statistics">
  {#if !now || now.packets === 0}
    <p class="empty">{now ? text.capture.noMatches : text.capture.nothing}</p>
  {:else}
    <p class="caption">
      {t.total(now.packets, formatBytes(now.bytes), formatDuration(now.duration_us))}
    </p>

    {#if now.notes.length > 0}
      <div class="chips" role="group" aria-label={t.problems}>
        {#each now.notes as noted (noted.note)}
          <button class="chip" onclick={() => onfilter(NOTE_FILTERS[noted.note])}
            >{names[noted.note]}: {noted.packets.toLocaleString('en-US')}</button
          >
        {/each}
      </div>
    {/if}

    <h3>{t.overTime(now.step_seconds)}</h3>
    <div class="chart" role="img" aria-label={t.overTimeLabel(formatBytes(most), now.step_seconds)}>
      {#each now.over_time as step (step.at)}
        <span
          title={t.step(step.at, step.packets, formatBytes(step.bytes))}
          style="height: {(step.bytes / most) * 100}%"
        ></span>
      {/each}
    </div>

    <h3>{t.protocols}</h3>
    <table>
      <thead>
        <tr><th>{t.protocol}</th><th class="n">{t.share}</th><th class="n">{t.packets}</th><th class="n">{t.bytes}</th></tr>
      </thead>
      <tbody>
        {#each now.protocols as protocol, index (index)}
          <tr>
            <td style="padding-left: {8 + protocol.depth * 14}px">{protocol.name}</td>
            <td class="n">{share(protocol.bytes).toFixed(1)}%</td>
            <td class="n">{protocol.packets.toLocaleString('en-US')}</td>
            <td class="n">{formatBytes(protocol.bytes)}</td>
          </tr>
        {/each}
      </tbody>
    </table>

    <h3>{t.conversations}</h3>
    <table>
      <thead>
        <tr><th>{t.between}</th><th>{t.protocol}</th><th class="n">→</th><th class="n">←</th><th class="n">{t.lasted}</th><th></th></tr>
      </thead>
      <tbody>
        {#each now.conversations as talk, index (index)}
          <tr>
            <td class="mono">{talk.a} ↔ {talk.b}</td>
            <td>{talk.protocol}</td>
            <td class="n">{formatBytes(talk.bytes_a_to_b)}</td>
            <td class="n">{formatBytes(talk.bytes_b_to_a)}</td>
            <td class="n">{formatDuration(talk.duration_us)}</td>
            <td class="n">
              {#if talk.stream}
                {@const stream = talk.stream}
                <button class="link" onclick={() => onfilter(streamFilter(stream))}
                  >{t.show}</button
                >
                <button class="link" onclick={() => onfollow(stream)}>{t.follow}</button>
              {/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>

    <h3>{t.endpoints}</h3>
    <table>
      <thead>
        <tr><th>{t.address}</th><th class="n">{t.sent}</th><th class="n">{t.received}</th><th></th></tr>
      </thead>
      <tbody>
        {#each now.endpoints as endpoint (endpoint.address)}
          <tr>
            <td class="mono">{endpoint.address}</td>
            <td class="n">{formatBytes(endpoint.bytes_sent)}</td>
            <td class="n">{formatBytes(endpoint.bytes_received)}</td>
            <td class="n"
              ><button class="link" onclick={() => onfilter(addressFilter(endpoint.address))}
                >{t.show}</button
              ></td
            >
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
</div>
