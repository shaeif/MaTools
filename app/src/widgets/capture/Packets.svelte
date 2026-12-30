<script lang="ts">
  // The packets in a list, newest at the bottom, and the picked one below.
  import { tick } from 'svelte';
  import { keep } from '../../lib/state/remember.svelte';
  import { text } from '../../lib/text';
  import { addressFilter, clockTime, sinceStart, streamFilter, tone, type Stream } from './capture';
  import type { PacketList } from './list.svelte';
  import PacketView from './PacketView.svelte';

  interface Props {
    list: PacketList;
    running: boolean;
    /** What to say when there are no packets. */
    empty: string;
    onfollow: (stream: Stream) => void;
    onfilter: (filter: string) => void;
  }
  let { list, running, empty, onfollow, onfilter }: Props = $props();

  const t = text.capture;
  let picked: number | undefined = $state();
  let sinceBeginning = $state(true);
  keep('capture.since', () => sinceBeginning, (kept) => (sinceBeginning = kept));
  let scroller: HTMLElement | undefined = $state();

  const current = $derived(list.rows.find((packet) => packet.id === picked));

  function time(at: number): string {
    return sinceBeginning && list.start_us !== undefined
      ? sinceStart(at, list.start_us)
      : clockTime(at);
  }

  // Stay at the newest packets, unless the technician scrolled up.
  $effect(() => {
    if (list.rows.length > 0 && list.following && scroller) {
      scroller.scrollTop = scroller.scrollHeight;
    }
  });

  function scrolled() {
    if (!scroller) return;
    const left = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight;
    list.following = left < 30 && picked === undefined;
  }

  function pick(id: number | undefined) {
    picked = id;
    list.following = false;
  }

  async function older() {
    const height = scroller?.scrollHeight ?? 0;
    await list.older();
    await tick();
    // The rows that were there stay where they were.
    if (scroller) scroller.scrollTop += scroller.scrollHeight - height;
  }

  async function newest() {
    picked = undefined;
    list.following = true;
    await tick();
    if (scroller) scroller.scrollTop = scroller.scrollHeight;
  }

  async function move(event: KeyboardEvent) {
    const steps: Record<string, number> = { ArrowDown: 1, ArrowUp: -1, PageDown: 15, PageUp: -15 };
    const last = list.rows.length - 1;
    let to: number;
    if (event.key === 'Home') to = 0;
    else if (event.key === 'End') to = last;
    else if (event.key in steps) {
      const at = list.rows.findIndex((packet) => packet.id === picked);
      to = at < 0 ? last : Math.min(Math.max(at + steps[event.key], 0), last);
    } else return;
    event.preventDefault();
    if (last < 0) return;
    pick(list.rows[to].id);
    await tick();
    scroller?.querySelector('[aria-selected="true"]')?.scrollIntoView?.({ block: 'nearest' });
  }
</script>

<div class="table">
  <div class="line head">
    <span class="number">{t.columns.number}</span>
    <button
      class="time"
      title={t.changeTime}
      aria-label={t.changeTime}
      onclick={() => (sinceBeginning = !sinceBeginning)}
      >{sinceBeginning ? t.columns.since : t.columns.time}</button
    >
    <span class="address">{t.columns.source}</span>
    <span class="address">{t.columns.destination}</span>
    <span class="protocol">{t.columns.protocol}</span>
    <span class="length">{t.columns.length}</span>
    <span class="info">{t.columns.info}</span>
  </div>
  <div
    class="lines"
    role="listbox"
    tabindex="0"
    aria-label={t.packetList}
    bind:this={scroller}
    onscroll={scrolled}
    onkeydown={move}
  >
    {#if list.hasOlder && list.rows.length > 0}
      <button class="link older" onclick={older}>{t.older}</button>
    {/if}
    {#each list.rows as packet (packet.id)}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div
        class="line {tone(packet)}"
        role="option"
        tabindex="-1"
        aria-selected={packet.id === picked}
        onclick={() => pick(packet.id)}
      >
        <span class="number">{packet.id}</span>
        <span class="time">{time(packet.time_us)}</span>
        <span class="address" title={packet.source}>{packet.source}</span>
        <span class="address" title={packet.destination}>{packet.destination}</span>
        <span class="protocol">{packet.protocol}</span>
        <span class="length">{packet.length}</span>
        <span class="info" title={packet.info}
          >{#if packet.note}<b>[{t.notes[packet.note]}]</b>{' '}{/if}{packet.info}</span
        >
      </div>
    {:else}
      <p class="empty">{empty}</p>
    {/each}
  </div>
</div>
{#if running && !list.following && list.rows.length > 0}
  <button class="link newest" onclick={newest}>{t.newest}</button>
{/if}

{#if current}
  <div class="row actions">
    <strong class="grow">{t.packet(current.id)}</strong>
    {#if current.stream}
      {@const stream = current.stream}
      <button class="button small" onclick={() => onfollow(stream)}>{t.follow}</button>
      <button class="button small" onclick={() => onfilter(streamFilter(stream))}
        >{t.onlyConversation}</button
      >
    {/if}
    {#if current.source}
      <button class="button small" onclick={() => onfilter(addressFilter(current.source))}
        >{t.only(current.source)}</button
      >
    {/if}
    <button class="button small" onclick={() => (picked = undefined)}>{t.closeDetails}</button>
  </div>
  <PacketView id={current.id} />
{/if}
