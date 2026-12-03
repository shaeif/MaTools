<script lang="ts">
  // The small IP Config widget: the chosen adapter, its address and whether
  // it uses DHCP, kept live.
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { useWidgetMemory } from '../../lib/window/context';
  import { formatSpeed } from './adapters';
  import { IpConfigLive } from './live.svelte';

  const t = text.ipConfig;
  const service = useServiceState();
  const live = new IpConfigLive(useServiceClient(), useWidgetMemory());

  const connected = $derived(service.status?.state === 'connected');
  const chosen = $derived(live.chosen);
  const main = $derived(chosen?.addresses[0]);
  const speed = $derived(
    chosen?.connected && chosen.speed_bps ? formatSpeed(chosen.speed_bps) : t.noLink,
  );

  onMount(() => live.listen());

  $effect(() => {
    if (connected) live.refresh();
  });
</script>

{#if live.failed}
  <p class="note" role="alert">{t.unavailable}</p>
{:else if live.adapters && !chosen}
  <p class="note" role="status">{t.noAdapters}</p>
{:else if chosen}
  <div class="line">
    <span class="dot" class:ok={chosen.connected} aria-hidden="true"></span>
    <span class="name">{chosen.name}</span>
  </div>
  <div class="address">{main?.address ?? t.none}</div>
  <div class="sub">{main ? `/${main.prefix} · ${speed}` : speed}</div>
  <div class="mode">
    <span class="badge">{chosen.dhcp ? t.dhcpBadge : t.staticBadge}</span>
  </div>
{/if}

<style>
  .note {
    margin: 0;
    font-size: 12px;
    color: var(--sub);
  }
  .line {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 6px;
    font-size: 12px;
    color: var(--sub);
    min-width: 0;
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
  .address {
    font: 500 19px 'JetBrains Mono', Consolas, monospace;
    letter-spacing: -0.5px;
    white-space: nowrap;
  }
  .sub {
    font-size: 12px;
    color: var(--sub);
  }
  .mode {
    margin-top: auto;
  }
  .badge {
    padding: 2px 10px;
    border-radius: 10px;
    background: var(--soft);
    color: var(--accent-text);
    font-weight: 600;
    font-size: 11px;
  }
</style>
