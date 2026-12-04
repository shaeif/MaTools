<script lang="ts">
  // The small Traffic widget: the watched adapter's download and upload
  // speed and the last minute of downloads, live.
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { useWidgetMemory } from '../../lib/window/context';
  import Sparkline from '../ping/Sparkline.svelte';
  import { TrafficLive } from './live.svelte';
  import { rate } from './traffic';

  const t = text.traffic;
  const service = useServiceState();
  const live = new TrafficLive(useServiceClient(), useWidgetMemory());

  const connected = $derived(service.status?.state === 'connected');
  const adapter = $derived(live.adapter);
  const down = $derived(rate(live.watched?.now?.received_bps ?? 0));
  const up = $derived(rate(live.watched?.now?.sent_bps ?? 0));
  const downloads = $derived((live.watched?.history ?? []).map((s) => s.received_bps));

  onMount(() => live.listen());

  $effect(() => {
    if (connected) live.refresh();
  });
</script>

{#snippet speed(label: string, value: { value: string; unit: string }, icon: string, kind: string)}
  <div class="speed {kind}">
    <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round">{@html icon}</svg>
    <span class="hidden">{label}</span>
    <span class="number">{value.value}</span>
    <span class="unit">{value.unit}</span>
  </div>
{/snippet}

{#if adapter}
  <div class="line">
    <span class="dot" class:ok={adapter.connected} aria-hidden="true"></span>
    <span class="name">{adapter.name}</span>
  </div>
  {@render speed(t.download, down, '<path d="M12 4v14M6 12l6 6 6-6"></path>', 'down')}
  {@render speed(t.upload, up, '<path d="M12 20V6M6 12l6-6 6 6"></path>', 'up')}
  <div class="foot">
    <Sparkline values={downloads} width={150} height={22} label={t.downloadTrend} />
  </div>
{/if}

<style>
  .line {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 6px;
    min-width: 0;
    font-size: 12px;
    color: var(--sub);
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--off);
  }
  .dot.ok {
    background: var(--ok);
  }
  .speed {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 2px;
    white-space: nowrap;
  }
  .speed svg {
    flex: none;
  }
  .down svg {
    color: var(--accent);
  }
  .up svg {
    color: var(--upload);
  }
  .number {
    font: 500 19px 'JetBrains Mono', Consolas, monospace;
    letter-spacing: -0.5px;
  }
  .unit {
    font-size: 12px;
    color: var(--sub);
  }
  .hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
    white-space: nowrap;
  }
  .foot {
    margin-top: auto;
    display: flex;
  }
</style>
